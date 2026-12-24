"""MusicXML (ROADMAP 77): a file as notation programs write them imported (Score > Import MusicXML...): its
tracks, notes and markings, the project's tempo map, keys and credits; packed (.mxl); one undo step; into a
project that has its own bars; a file that isn't one. Then that score exported and imported again: the same.

usage: python tests/test_musicxml.py"""
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
sys.path.insert(0, str(Path(__file__).parent.parent / "tools"))
from luaenv import to_py  # noqa: E402
from test_editing import Session  # noqa: E402

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail and not ok else ""))


D = 4       # (divisions: a sixteenth)


def note(p, dur, typ="quarter", more="", notations="", staff=None, voice=1, chord=False, tie=""):
    """p: "F#4", None a rest; tie: "start", "stop", both with a space"""
    if p:
        alter = {"#": "<alter>1</alter>", "b": "<alter>-1</alter>"}.get(p[1], "")
        what = f"<pitch><step>{p[0]}</step>{alter}<octave>{p[-1]}</octave></pitch>"
    else:
        what = "<rest/>"
    ties = "".join(f'<tie type="{t}"/>' for t in tie.split())
    return ("<note>" + ("<chord/>" if chord else "") + what + f"<duration>{dur}</duration>{ties}<voice>{voice}</voice><type>{typ}</type>"
            + (f"<staff>{staff}</staff>" if staff else "") + (f"<notations>{notations}</notations>" if notations else "") + more + "</note>")


def direction(what, more="", staff=None):
    return f"<direction><direction-type>{what}</direction-type>" + (f"<staff>{staff}</staff>" if staff else "") + more + "</direction>"


def attributes(key, clefs, first=True, more="", time="<time><beats>3</beats><beat-type>4</beat-type></time>"):
    c = "".join(f'<clef number="{i + 1}"><sign>{s}</sign><line>{n}</line></clef>' for i, (s, n) in enumerate(clefs))
    return (f"<attributes><divisions>{D}</divisions><key><fifths>{key}</fifths></key>{time}"
            + (f"<staves>{len(clefs)}</staves>" if len(clefs) > 1 else "") + c + more + "</attributes>")


# a pickup beat, then four bars of 3/4 (the third repeated twice, the last in 2/4 after a rit.)
FLUTE = [
    attributes(2, [("G", 2)]) + direction("<rehearsal>A</rehearsal>")
    + direction('<metronome><beat-unit>quarter</beat-unit><per-minute>90</per-minute></metronome>', '<sound tempo="90"/>')
    + direction("<dynamics><p/></dynamics>")
    + note("F#5", 4, notations='<slur type="start" number="1"/>', more='<lyric number="1"><syllabic>begin</syllabic><text>Glo</text></lyric>'),
    direction('<wedge type="crescendo"/>')
    + note("G5", 4, notations='<slur type="stop" number="1"/><articulations><staccato/></articulations>', more='<lyric number="1"><syllabic>end</syllabic><text>ri</text></lyric>')
    + note("A#5", 4, notations="<articulations><accent/><tenuto/></articulations>") + note("B5", 4, tie="start") + direction('<wedge type="stop"/>'),
    direction("<dynamics><f/></dynamics>") + note("B5", 4, tie="stop")
    + "<note><grace slash=\"yes\"/><pitch><step>C</step><alter>1</alter><octave>6</octave></pitch><voice>1</voice><type>eighth</type></note>"
    + note("B5", 8, "half", notations="<ornaments><trill-mark/></ornaments>"),
    '<barline location="left"><repeat direction="forward"/></barline>' + direction("<words>dolce</words>")
    + direction("<words>rit.</words>") + note("D5", 12, "half") + '<barline location="right"><repeat direction="backward"/></barline>',
    f"<attributes><time><beats>2</beats><beat-type>4</beat-type></time></attributes>"
    + direction("<words>a tempo</words>", '<sound tempo="90"/>') + direction("<dynamics><sfz/></dynamics>")
    + note("E5", 8, "half", notations="<fermata/><technical><fingering>3</fingering></technical>"),
]
CLARINET = [
    attributes(4, [("G", 2)], more="<transpose><diatonic>-1</diatonic><chromatic>-2</chromatic></transpose>") + note(None, 4),
    direction("<dynamics><mf/></dynamics>") + note("E4", 12, "half"), note("G#4", 12, "half"),
    note("A4", 4) + note(None, 8), note("E4", 8, "half")]
PIANO = [
    attributes(2, [("G", 2), ("F", 4)]) + note("A4", 4, staff=1) + "<backup><duration>4</duration></backup>" + note(None, 4, staff=2, voice=5),
    direction('<pedal type="start"/>', staff=2) + "<harmony><root><root-step>B</root-step></root><kind text=\"m7\">minor-seventh</kind></harmony>"
    + note("D5", 12, "half", staff=1) + note("F#5", 12, "half", staff=1, chord=True)
    + "<backup><duration>12</duration></backup>" + note("B4", 4, staff=1, voice=2) + "<forward><duration>8</duration></forward>"
    + "<backup><duration>12</duration></backup>" + note("B2", 4, staff=2, voice=5) + note("F#3", 4, staff=2, voice=5) + note("D4", 4, staff=2, voice=5)
    + direction('<pedal type="stop"/>', staff=2),
    note("D5", 12, "half", staff=1) + "<backup><duration>12</duration></backup>" + note("B2", 12, "half", staff=2, voice=5),
    note("D5", 12, "half", staff=1) + "<backup><duration>12</duration></backup>" + note("B2", 12, "half", staff=2, voice=5),
    note("C#5", 8, "half", staff=1) + "<backup><duration>8</duration></backup>" + note("A2", 8, "half", staff=2, voice=5)]


def hit(step, octave, inst, dur=4, head=""):
    return (f"<note><unpitched><display-step>{step}</display-step><display-octave>{octave}</display-octave></unpitched><duration>{dur}</duration>"
            + (f'<instrument id="{inst}"/>' if inst else "") + "<voice>1</voice><type>quarter</type>" + (f"<notehead>{head}</notehead>" if head else "") + "</note>")


DRUMS = [attributes(0, [("percussion", 2)]) + note(None, 4),
         hit("F", 4, "P4-I37") + hit("C", 5, "") + hit("G", 5, "", head="x"), note(None, 12), note(None, 12), note(None, 8)]


def document():
    parts = {"P1": FLUTE, "P2": CLARINET, "P3": PIANO, "P4": DRUMS}
    bars = "".join(f'<part id="{k}">' + "".join(f'<measure number="{i}"' + (' implicit="yes"' if i == 0 else "") + f">{b}</measure>" for i, b in enumerate(p)) + "</part>"
                   for k, p in parts.items())
    return ('<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE score-partwise PUBLIC "-//Recordare//DTD MusicXML 4.0 Partwise//EN" "http://www.musicxml.org/dtds/partwise.dtd">\n'
            '<score-partwise version="4.0"><work><work-title>Étude &amp; Air</work-title></work><identification><creator type="composer">C. Omposer</creator></identification>'
            '<part-list><part-group type="start" number="1"><group-name>Winds</group-name><group-symbol>bracket</group-symbol></part-group>'
            '<score-part id="P1"><part-name>Flute</part-name><part-abbreviation>Fl.</part-abbreviation></score-part>'
            '<score-part id="P2"><part-name>Clarinet in Bb</part-name></score-part><part-group type="stop" number="1"/>'
            '<score-part id="P3"><part-name>Piano</part-name></score-part>'
            '<score-part id="P4"><part-name>Drumset</part-name><score-instrument id="P4-I37"><instrument-name>Kick</instrument-name></score-instrument>'
            '<midi-instrument id="P4-I37"><midi-unpitched>37</midi-unpitched></midi-instrument></score-part></part-list>' + bars + "</score-partwise>")


folder = Path(tempfile.mkdtemp())
(folder / "Air.musicxml").write_text(document(), encoding="utf-8")
with zipfile.ZipFile(folder / "Air.mxl", "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("META-INF/container.xml", '<container><rootfiles><rootfile full-path="in/score.xml"/></rootfiles></container>')
    z.writestr("in/score.xml", document())

CAPTURE = """for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end"""


def session(setup):
    s = Session(setup + '\nMOCK.projext = MOCK.projext or {}')
    s.idle(3)
    s.lua.execute(CAPTURE)
    return s


def load(s, path):
    """the file imported, chosen in REAPER's dialog: what the user's told"""
    s.lua.execute(f'MOCK.ST.notice = nil; MOCK.ST.said = nil; MOCK.user_file = [[{path.as_posix()}]]; MOCK.ribbon("import")')
    s.idle(3)
    return s.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text"), s.lua.eval("MOCK.ST.said and MOCK.ST.said.text")


def tracks(s):
    """the project's tracks: name, folder depth, notes (start, length in ticks, pitch, channel), what's kept with them"""
    out = []
    for t in s.lua.eval("MOCK.tracks").values():
        notes, kept, ccs = [], {}, []
        for it in t["items"].values():
            notes += [(n[1], n[2] - n[1], n[3], n[6] or 0) for n in it["notes"].values()]
            ccs += [(int(c[1]), c[2], c[3], c[4] if isinstance(c[4], int) else 0) for c in it["ccs"].values()]
            kept = {k.replace("ScoreEditor.", ""): v for k, v in dict((it.take.ext or s.lua.table()).items()).items()}
        out.append({"name": t["name"], "depth": t["I_FOLDERDEPTH"], "notes": sorted(notes), "ccs": sorted(ccs), "take": kept, "track": {k.replace("P_EXT:ScoreEditor.", "").replace("ScoreEditor.", ""): v for k, v in dict(t["ext"].items()).items()}})
    return out


def wrap(parts, bars):
    """a document of these parts ((id, name, more)...), its bars one string each for each part"""
    return ('<score-partwise version="4.0"><part-list>' + "".join(f'<score-part id="{i}"><part-name>{n}</part-name>{m}</score-part>' for i, n, m in parts) + "</part-list>"
            + "".join(f'<part id="{i}">' + "".join(f'<measure number="{k + 1}">{b}</measure>' for k, b in enumerate(bars[i])) + "</part>" for i, _, _ in parts) + "</score-partwise>")


# 4/4: a harp whose hands middle C parts, crossing nothing; a viola: a triplet, an 8va, a tremolo, a clef change,
# "cresc." with its dashes, col legno, endings, a D.C. al Fine, a cadenza; a cue note and a quarter tone left out
FOUR = "<time><beats>4</beats><beat-type>4</beat-type></time>"
SHIFT = '<octave-shift type="{}" size="8" number="1"/>'
SIGNS = [("C", 3)]
TRIPLET = "<time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification>"


def third(p, k):
    return (f"<note><pitch><step>{p}</step><octave>4</octave></pitch><duration>8</duration><voice>1</voice><type>quarter</type>{TRIPLET}"
            + ("<notations><tuplet type=\"%s\"/></notations>" % k if k else "") + "</note>")


VIOLA = [
    attributes(-3, SIGNS, time=FOUR).replace(f"<divisions>{D}<", "<divisions>12<")
    + third("C", "start") + third("D", "") + third("Eb"[0], "stop").replace("</step><octave>", "</step><alter>-1</alter><octave>")
    + direction("<words>cresc.</words>") + direction('<dashes type="start" number="2"/>')
    + note("G4", 24, "half", notations="<ornaments><tremolo type=\"single\">2</tremolo></ornaments>") + direction('<dashes type="stop" number="2"/>'),
    '<barline location="left"><ending number="1" type="start"/></barline>' + direction("<dynamics><f/></dynamics>") + direction("<words>col legno</words>")
    + note("C5", 24, "half") + direction(SHIFT.format("down")) + note("D5", 24, "half") + direction(SHIFT.format("stop"))
    + '<barline location="right"><ending number="1" type="stop"/><repeat direction="backward"/></barline>',
    '<barline location="left"><ending number="2" type="start"/></barline>'
    + "<attributes><key><fifths>1</fifths></key><clef><sign>G</sign><line>2</line></clef></attributes>" + direction("<words>arco</words>")
    + note("F#5", 24, "half") + "<note><cue/><pitch><step>A</step><octave>4</octave></pitch><duration>24</duration><voice>1</voice></note>"
    + "<note><pitch><step>B</step><alter>-0.5</alter><octave>4</octave></pitch><duration>24</duration><voice>1</voice><type>half</type></note>"
    + direction("<words>Fine</words>", '<sound fine="yes"/>') + '<barline location="right"><ending number="2" type="discontinue"/></barline>',
    '<attributes><time print-object="no"><beats>4</beats><beat-type>4</beat-type></time></attributes>'
    + note("G5", 60) + direction("<words>D.C. al Fine</words>", '<sound dacapo="yes"/>')]
HARP = [
    attributes(-3, [("G", 2), ("F", 4)], time=FOUR).replace(f"<divisions>{D}<", "<divisions>1<") + direction("<dynamics><mp/></dynamics>", staff=1)
    + note("G4", 4, "whole", staff=1, notations='<slur type="start"/><arpeggiate/>') + "<backup><duration>4</duration></backup>" + note("C3", 4, "whole", staff=2, voice=5),
    '<barline location="left"><ending number="1" type="start"/></barline>' + note("Ab4", 4, "whole", staff=1, notations='<slur type="stop"/>') + "<backup><duration>4</duration></backup>" + note("C3", 4, "whole", staff=2, voice=5)
    + '<barline location="right"><ending number="1" type="stop"/><repeat direction="backward"/></barline>',
    '<barline location="left"><ending number="2" type="start"/></barline><attributes><key><fifths>1</fifths></key></attributes>'
    + note("G4", 4, "whole", staff=1) + '<barline location="right"><ending number="2" type="discontinue"/></barline>', note("B4", 5, staff=1)]
SECOND = wrap([("P1", "Harp", ""), ("P2", "Viola", "")], {"P1": HARP, "P2": VIOLA})

EMPTY = 'MOCK.setup({}, {}); MOCK.ext["ScoreEditor/page"] = "1"'


def project(s):
    return {k.replace("ScoreEditor/", ""): v for k, v in dict(to_py(s.lua.eval("MOCK.projext"))).items() if v}


def tempos(s):
    return [(round(m["qn"], 2), round(m["bpm"], 1), bool(m.get("lin")), f"{m['num']}/{m['den']}" if m["num"] else "") for m in to_py(s.lua.eval("MOCK.markers"))]


def by_name(s):
    return {t["name"]: t for t in tracks(s)}


def same(a, b):
    """two sessions' tracks, but for the abbreviations and what a note's neighbours are said to be"""
    def plain(ts):
        return [(t["name"], t["depth"], t["notes"], t["ccs"], {k: v for k, v in t["take"].items() if v and not k.endswith("ornament")},
                 {k: v for k, v in t["track"].items() if v}) for t in ts]
    a, b = plain(tracks(a)), plain(tracks(b))
    return a == b, [(x, y) for x, y in zip(a, b) if x != y]


# ---- a file as MuseScore or Sibelius write it, into an empty project ----
s = session(EMPTY)
said = load(s, folder / "Air.musicxml")
t = by_name(s)
P = "P_EXT:"
check("imported: said how much", said == ("Imported Air.musicxml: 4 instruments.", None), said)
check("a track for each instrument, the bracket's in a folder, the piano's hands (over middle C) in another",
      [(x["name"], x["depth"]) for x in tracks(s)] == [("Winds", 1), ("Flute", 0), ("Clarinet in Bb", -1), ("Piano", 1), ("R.H.", 0), ("L.H.", -1), ("Drumset", 0)], tracks(s))
fl = t["Flute"]
layer = fl["take"][P + "layer"].split()[1:]
check("the notes as written: tied ones one, a staccato one whole, the grace note before its own",
      [":".join(r.split(":")[:3]) for r in layer] == ["0:78:960", "960:79:960", "1920:82:960", "2880:83:1920", "4680:85:120", "4800:83:1920", "6720:74:2880", "9600:76:1920"]
      and fl["take"][P + "grace"] == "4680:a", layer)
check("...played as the marks ask: staccato half as long, the slur's first note into the next, the trill's notes",
      (960, 480, 79, 0) in fl["notes"] and fl["notes"][0][1] > 960 and len([n for n in fl["notes"] if 4800 <= n[0] < 6720]) == 16, fl["notes"])
check("staccato, tenuto, accent, slur and sfz on their lanes", [c for c in fl["ccs"] if c[1] != 11]
      == [(0, 19, 1, 0), (959, 15, 3, 0), (1919, 15, 0, 0), (1919, 19, 0, 0), (1919, 24, 1, 0), (1919, 25, 8, 0), (2879, 24, 0, 0), (2879, 25, 0, 0), (9599, 25, 8, 0)], fl["ccs"])
check("p, a crescendo to f", [(c[2], c[3]) for c in fl["ccs"] if c[1] == 11] == [(49, 0), (49, 1), (96, 0)], fl["ccs"])
check("rehearsal mark, text, sfz and fingering on their notes; the ornament",
      fl["take"][P + "custom_marks"] == "0.000|78||A|rehearsal;6720.000|74|none|dolce;9600.000|76|sfz|sfz;9600.000|76||3|fingering" and fl["take"][P + "ornament"] == "4800:tr:2:2", fl["take"])
check("the words sung, the short name (a usual one isn't kept)", fl["track"]["lyrics"] == "0\t-\tGlo\n1\t\tri\n" and "abbr" not in fl["track"], fl["track"])
check("a transposing instrument's notes as they sound", [n[2] for n in t["Clarinet in Bb"]["notes"]] == [62, 66, 67, 62], t["Clarinet in Bb"])
rh, lh = t["R.H."], t["L.H."]
check("each hand's own notes, the second voice on channel 2, the pedal for both, the chord symbol",
      (960, 960, 71, 1) in rh["notes"] and (2880, 960, 62, 0) in lh["notes"] and rh["ccs"] == lh["ccs"] == [(959, 64, 127, 0), (3838, 64, 0, 0)]
      and rh["take"][P + "custom_marks"] == "960.000|74||Bm7|chord", (rh, lh))
check("...the left hand playing through the right's track", s.lua.eval("MOCK.tracks[6].sends[1].dest == MOCK.tracks[5]"))
check("drums by their MIDI note, else by where they're written", [n[2] for n in t["Drumset"]["notes"]] == [36, 38, 42], t["Drumset"])
p = project(s)
check("the project's keys, repeats, title and composer; shown transposed", (p["keys"], p["repeats"], p["credit_title"], p["credit_composer"], p["written"])
      == ("0:2", "3:start,end2;", "Étude & Air", "C. Omposer", "1"), p)
check("the tempo map: a pickup bar, 3/4, the rit. to a fifth slower, a tempo with its fermata, 2/4", tempos(s)
      == [(0, 90, False, "1/4"), (1, 90, False, "3/4"), (7, 90, True, ""), (9.98, 72, False, ""), (10, 60, False, "2/4"), (12, 90, False, "")], tempos(s))
check("one undo step", (to_py(s.mock.undo) or {}) == ["Score Editor: import MusicXML"], to_py(s.mock.undo))

z = session(EMPTY)
said = load(z, folder / "Air.mxl")
check("packed (.mxl): the same", said[0] == "Imported Air.mxl: 4 instruments." and same(s, z)[0], (said, same(s, z)[1]))

# ---- there and back ----
def value(v):
    """a setting's value: a number however it's written"""
    try:
        return float(v)
    except (TypeError, ValueError):
        return v


def again(s, name):
    s.lua.execute(f'MOCK.user_input = "{(folder / name).as_posix()}|musicxml"; MOCK.ribbon("export")')
    s.idle(3)
    ET.parse(folder / f"{name}.musicxml")
    b = session(EMPTY)
    load(b, folder / f"{name}.musicxml")
    ok, how = same(s, b)
    pa, pb = project(s), project(b)
    off = {k: (pa.get(k), pb.get(k)) for k in pa.keys() | pb.keys() if value(pa.get(k)) != value(pb.get(k)) and k not in ("tempo_beats",)}
    return ok and not off, (how, off), b


ok, how, b = again(s, "Again")
check("exported and imported: the same tracks, notes, markings, keys, repeats and credits", ok, how)
xml = (folder / "Again.musicxml").read_text(encoding="utf-8")
check("...the folder's name, the piano one part of two staves, the rit.'s goal", "<group-name>Winds</group-name>" in xml and xml.count("<score-part ") == 4 and "<staves>2</staves>" in xml
      and '<sound tempo="72">' in xml)

# the page: Letter on its side, wider margins, small staves
s.idle(2)                                   # (back from the other session: a frame first, as REAPER runs)
s.lua.execute('MOCK.user_input = "6|0|3|Letter landscape|15"; MOCK.ribbon("page_setup")')
s.idle(3)
ok, how, b = again(s, "Letter")
xml = (folder / "Letter.musicxml").read_text(encoding="utf-8")
page = [project(b).get(k) for k in ("staff_mm", "paper_w", "paper_h", "margin")]
check("the staves' size and the paper go with it", ok and [value(v) for v in page] == [6, 279.4, 215.9, 15] and "<millimeters>6</millimeters>" in xml, (how, page))
s.lua.execute(f'MOCK.user_input = "{(folder / "Letter").as_posix()}|svg"; MOCK.ribbon("export")')
s.idle(3)
svg = [f.read_text(encoding="utf-8") for f in sorted(folder.glob("Letter*.svg"))]
check("...and the pages exported are that size", svg and all('width="279.400mm" height="215.900mm"' in x for x in svg), [x[:120] for x in svg])

(folder / "second.xml").write_text(SECOND, encoding="utf-8")
s = session(EMPTY)
said = load(s, folder / "second.xml")
t = by_name(s)
check("what the editor doesn't have, said", said[0] == "Imported second.xml: 2 instruments. Left out: cue notes (1), quarter tones (1).", said)
check("a harp whose hands middle C parts: one track", list(t) == ["Harp", "Viola"], list(t))
va = t["Viola"]
check("a triplet of quarters, two strokes of tremolo, col legno to arco", va["notes"][:3] == [(0, 640, 60, 0), (640, 640, 62, 0), (1280, 640, 63, 0)]
      and [c for c in va["ccs"] if c[1] in (102, 18)] == [(1919, 102, 2, 0), (3839, 18, 15, 0), (3839, 102, 0, 0), (7679, 18, 0, 0)], va)
check("a clef change, 8va, cresc. as text", (va["take"][P + "clefs"], va["take"][P + "ottava"]) == ("7680:treble;", "5760:7680:1;") and va["track"].get("pins_text"), va)
p = project(s)
check("the endings, Fine, D.C. al Fine, a change of key, a cadenza's bar unmeasured", (p["repeats"], p["keys"], p["unmeasured"])
      == ("1:end2,ending1*1;2:fine,ending2*1;3:dc al fine;", "0:-3;2:1", "12.000000:5.000000:5/4;"), p)
ok, how, _ = again(s, "Again2")
check("there and back: the same", ok, how)

# ---- a file's lines and pages, a 15ma ----
long = SHIFT.replace('size="8"', 'size="15"')
LINES = [attributes(0, [("G", 2)], time=FOUR) + direction(long.format("down")) + note("C7", 16, "whole") + direction(long.format("stop")),
         note("C5", 16, "whole"), '<print new-system="yes"/>' + note("C5", 16, "whole"), note("C5", 16, "whole"), '<print new-page="yes"/>' + note("C5", 16, "whole")]
(folder / "lines.xml").write_text(wrap([("P1", "Flute", "")], {"P1": LINES}), encoding="utf-8")
ln = session(EMPTY)
said = load(ln, folder / "lines.xml")
check("its lines and pages, its 15ma line", project(ln)["breaks"] == "1:line 3:page" and by_name(ln)["Flute"]["take"][P + "ottava"] == "0:3840:2;" and "Left out" not in said[0],
      (project(ln), tracks(ln), said))
ok, how, _ = again(ln, "Again3")
check("...there and back", ok, how)

# ---- a score by bars, not by parts ----
root = ET.fromstring(SECOND)
by_bar = ET.Element("score-timewise")
by_bar.append(root.find("part-list"))
for k in range(4):
    m = ET.SubElement(by_bar, "measure", number=str(k + 1))
    for part in root.findall("part"):
        ET.SubElement(m, "part", id=part.get("id")).extend(part.findall("measure")[k])
ET.ElementTree(by_bar).write(folder / "bars.xml")
w = session(EMPTY)
load(w, folder / "bars.xml")
check("a timewise file: the same", same(s, w)[0] and project(w)["repeats"] == p["repeats"], same(s, w)[1])

# ---- into a project with its own bars ----
own = session("""MOCK.setup({ { name = "Oboe", items = { { pos = 0, len = 4, notes = { { 0, 960, 72, false } }, ccs = {} } } } }, {})
MOCK.markers = { { qn = 0, bpm = 100, num = 4, den = 4 } }; MOCK.ext["ScoreEditor/page"] = "1" """)
was = project(own)
said = load(own, folder / "Air.musicxml")
now = project(own)
check("a project with items keeps its tempo, bars, keys and title; said",
      "its tempo and time signatures are kept" in said[0] and tempos(own) == [(0, 100, False, "4/4")] and all(now.get(k) == was.get(k) for k in ("keys", "credit_title", "repeats")), (said, now))
check("...the tracks after its own, their notes where the file has them", [x["name"] for x in tracks(own)][:3] == ["Oboe", "Winds", "Flute"]
      and by_name(own)["Flute"]["notes"][1] == (960, 480, 79, 0) and len(by_name(own)["Oboe"]["notes"]) == 1, tracks(own)[:3])

# ---- files that aren't scores ----
for name, data, why in [("none.xml", None, "none.xml can't be imported: "), ("bad.xml", b"<score-partwise><part>", "bad.xml can't be imported: <part> isn't closed."),
                        ("other.xml", b"<html></html>", "other.xml can't be imported: it isn't a MusicXML score."), ("bad.mxl", b"PK\x03\x04nope", "bad.mxl can't be imported: its archive can't be unpacked."),
                        ("empty.xml", b"<score-partwise/>", "empty.xml can't be imported: no bars in it.")]:
    if data is not None:
        (folder / name).write_bytes(data)
    e = session(EMPTY)
    said = load(e, folder / name)
    check(f"{name}: said, nothing made", (said[1] or "").startswith(why) and not tracks(e) and not to_py(e.mock.undo), said)
s.lua.execute('MOCK.ST.notice = nil; MOCK.user_file = nil; MOCK.ribbon("import")')
s.idle(2)
check("no file chosen: nothing", s.lua.eval("MOCK.ST.notice") is None and len(to_py(s.mock.undo)) == 1)

print("\nAll passed." if not fails else f"\n{fails} failed.")
sys.exit(fails > 0)
