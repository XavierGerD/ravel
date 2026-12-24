"""The score's pages exported (Score tab > Export: SVG; PDF or PNG pages with the macOS extension), done by
the core (docs/HOSTS.md phase 7 step 3, the actions' nineteenth group; score_core/src/export.rs): what
REAPER's dialog asks and offers, what's typed in it done, the files written, the user told."""
import os
import sys
import tempfile
from pathlib import Path

from test_editing import Session
from luaenv import to_py

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


# (a page, or several: a line of its own for each bar, each on a page)
SETUP = """local notes = {}
for i = 0, 15 do notes[i + 1] = { i * 960, i * 960 + 960, 60 + i % 12, false } end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 8, notes = notes } } } }, {})
"""
PAGES = 'MOCK.projext["ScoreEditor/breaks"] = "0:page 1:page"\n'
MAC = """function reaper.ScoreEditor_Export(list, out, fmt, dpi)
  local f = io.open(list); MOCK.sent = { list = list, text = f:read("a"), out = out, fmt = fmt, dpi = dpi }; f:close()
  return MOCK.pages_made
end
"""
CAPTURE = """for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
  if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end"""


def session(extra=""):
    s = Session(SETUP + extra)
    s.idle(3)
    s.lua.execute(CAPTURE)
    return s


def export(s, typed=None, press='MOCK.ribbon("export")'):
    """the export done, this typed in its dialog (None: cancelled): what's said in the banner, the notice"""
    s.lua.execute("MOCK.ST.said = nil; MOCK.last_input = nil; MOCK.user_input = " + ("nil" if typed is None else f"[[{typed}]]"))
    before = s.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text")
    s.lua.execute(press + "; MOCK.user_input = nil")
    now = s.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text")
    s.said = s.lua.eval("MOCK.ST.said and MOCK.ST.said.text")
    return s.said, now if now != before else None


folder = Path(tempfile.mkdtemp())
here = folder.as_posix()

s = session(f"MOCK.project_path = [[{here}/My, Folder]]\n")
got = export(s)
d = s.mock.last_input
check("asked in REAPER's dialog: the project's folder (a comma in its name kept) and name, SVG and MusicXML alone without the macOS extension",
      d.title == "Export the score" and d.captions == "File (without its extension),Format: svg or musicxml,separator=|,extrawidth=320"
      and d.defaults == f"{here}/My, Folder/Song|svg", (d.title, d.captions, d.defaults))
check("...cancelled: nothing said, nothing written", got == (None, None) and not list(folder.iterdir()), got)
s.lua.execute("""MOCK.PV.act("credits", { typed = { 'Trio: "Le Lac" / No. 2?', "", "", "" } })""")
s.idle(2)
export(s)
check("...the score's title offered, without what a file's name can't have", s.mock.last_input.defaults == f"{here}/My, Folder/Trio Le Lac  No. 2|svg",
      s.mock.last_input.defaults)

undo = s.lua.eval("#(MOCK.undo or {})")
got = export(s, f"{here}/One.pdf| SVG ")
svg = (folder / "One.svg").read_text(encoding="utf-8") if (folder / "One.svg").exists() else ""
check("a file with another extension, the format in capitals: One.svg written, said",
      got == (None, f"Exported: {here}/One.svg") and svg.startswith("<svg ") and "Le Lac" in svg and svg.count("\ue0a4") + svg.count("\ue0a3") >= 8, (got, len(svg)))
check("...no undo step made", s.lua.eval("#(MOCK.undo or {})") == undo)
got = [export(s, t)[0] for t in (f"{here}/Two|pdf", f"{here}/Two|doc", f"{here}/Two", "|svg", f"{here}/Two|")]
check("a format it can't write, none, or no file: said", got == ["Give a file and one of the formats (svg or musicxml)."] * 5, got)
got = export(s, f"{here}/none/Two|svg")
check("a folder that isn't there: said, with the file", (got[0] or "").startswith(f"Export failed: {here}/none/Two.svg: ") and got[1] is None, got)

s = session(PAGES)
got = export(s, f"{here}/Three|svg")
names = sorted(p.name for p in folder.glob("Three*"))
check("three pages: three SVG files, said", got == (None, f"Exported: 3 SVG files: {here}/Three-1.svg ...") and names == ["Three-1.svg", "Three-2.svg", "Three-3.svg"],
      (got, names))

# (an 8va over bars 1 and 2, an 8vb over bar 3 alone, each bar a line: "(8)" said again on the second)
s = session('MOCK.projext["ScoreEditor/breaks"] = "0:line 1:line"\n')
s.lua.execute('require("score_reads").set_ottava(MOCK.tracks[1], "ottava", 0, 7680, 1); require("score_reads").set_ottava(MOCK.tracks[1], "ottava", 7680, 11520, -1)')
s.idle(3)
export(s, f"{here}/Ottava|svg")
svg = "".join(p.read_text(encoding="utf-8") for p in sorted(folder.glob("Ottava*")))
got = [svg.count(f">{t}<") for t in ("8va", "8vb", "(8)")]
check('an 8va going on over a line: "(8)" once, at the next line\'s start (75)', got == [1, 1, 1], got)

s = session(MAC + PAGES)
export(s)
check("with the macOS extension: PDF offered, the four formats named", s.mock.last_input.captions.startswith("File (without its extension),Format: pdf, png, svg or musicxml,")
      and s.mock.last_input.defaults.endswith("/Song|pdf"), (s.mock.last_input.captions, s.mock.last_input.defaults))
s.lua.execute("MOCK.pages_made = 3")
got, a = export(s, f"{here}/Four|pdf"), None
a = to_py(s.lua.eval("MOCK.sent")) or {}
check("...a PDF: the pages' drawing list given to it, then let go, said",
      got == (None, f"Exported: {here}/Four.pdf") and a.get("out") == f"{here}/Four.pdf" and a.get("fmt") == "pdf" and a.get("dpi") == 300
      and a.get("text", "").count("P 595.276 841.890\n") == 3 and not os.path.exists(a.get("list", here)), (got, {k: v for k, v in a.items() if k != "text"}))
got = export(s, f"{here}/Four|png")
check("...PNG pages: three files, said", got == (None, f"Exported: 3 PNG files: {here}/Four-1.png ...") and to_py(s.lua.eval("MOCK.sent"))["out"] == f"{here}/Four.png", got)
s.lua.execute("MOCK.pages_made = 1")
got = export(s, f"{here}/Four|png")
check("...one page: its file", got == (None, f"Exported: {here}/Four.png"), got)
s.lua.execute("MOCK.pages_made, MOCK.sent = 0, nil")
got = export(s, f"{here}/Four|pdf")
check("...none made: said, the list let go all the same", got == (None, "Export failed (could the file be written?)") and not list(folder.glob("*.scorelist.txt")), got)
s.lua.execute("MOCK.sent = nil")
got = export(s, f"{here}/Five|svg")
check("...SVG asked for: the core's, as without it", s.lua.eval("MOCK.sent == nil") and got[1] == f"Exported: 3 SVG files: {here}/Five-1.svg ..." and (folder / "Five-3.svg").exists(), got)

# ---- every part at once: each as it's exported when it's shown, the score left as it was
PARTS = """local all, two = {}, {}
for b = 0, 7 do all[#all + 1] = { b * 3840, (b + 1) * 3840, 72 + b % 5, false, 100, 0 } end
for _, b in ipairs({ 0, 7 }) do two[#two + 1] = { b * 3840, (b + 1) * 3840, 60, false, 100, 0 } end
local function item(notes) return { { pos = 0, len = 16, notes = notes, ccs = {} } } end
MOCK.setup({ { name = "Violin", items = item(all) }, { name = "Piano" },
             { name = "R.H.", parent = 2, items = item(two) }, { name = "L.H.", parent = 2, items = item(two) },
             { name = "violin", items = item(two) }, { name = "Hidden", items = item(all) }, { name = "A/B", items = item(all) } }, { 1 })
MOCK.tracks[6].ext = { ["P_EXT:ScoreEditor.hidden"] = "1" }
MOCK.projext["ScoreEditor/breaks"] = "3:line"; MOCK.projext["ScoreEditor/credit_title"] = "Trio"
MOCK.projext["ScoreEditor/part_layouts"] = '{"{guid-1}":{"breaks":"1:page"}}'
"""
NAMES = ["AB", "Piano", "Violin", "violin 2"]
s = session(PARTS)
VIEW = """(function() local r = {} for i, y in ipairs(MOCK.ST.pages.systems) do r[i] = y.m1 .. "-" .. y.m2 end
  return #MOCK.ST.layout.staves .. " " .. table.concat(r, " ") .. " " .. tostring(MOCK.ST.sel_mark and MOCK.ST.sel_mark.kind) end)()"""
s.click(s.heads()[0])
before = s.lua.eval(VIEW), len(s.selected()) if hasattr(s, "selected") else None, sorted(to_py(s.lua.eval("MOCK.projext")).items()), s.lua.eval("#(MOCK.undo or {})")
got = {}
for fmt in ("svg", "musicxml"):
    got[fmt] = export(s, f"{here}/Every|{fmt}", 'MOCK.ribbon("export_parts")')
d = s.mock.last_input
check("every part: asked, the file's name without the part shown's", d.title == "Export every part" and d.captions.startswith("File (each part's name is added),Format: svg or musicxml,")
      and d.defaults.endswith("/Trio|svg"), (d.title, d.captions, d.defaults))
xml = {p.stem: p.read_text(encoding="utf-8") for p in folder.glob("Every*.musicxml")}
svgs = {p.stem: p.read_text(encoding="utf-8") for p in folder.glob("Every*.svg")}
check("...a file for each instrument shown (two of a name told apart; a hidden one not), the violin's two pages two",
      sorted(xml) == sorted(f"Every - {n}" for n in NAMES) and sorted(svgs) == sorted(["Every - AB", "Every - Piano", "Every - Violin-1", "Every - Violin-2", "Every - violin 2"]),
      (sorted(xml), sorted(svgs)))
check("...said", got["svg"] == (None, f"Exported: 4 parts: {here}/Every - Violin-1.svg ...") and got["musicxml"] == (None, f"Exported: 4 parts: {here}/Every - Violin.musicxml ..."), got)
after = s.lua.eval(VIEW), before[1], sorted(to_py(s.lua.eval("MOCK.projext")).items()), s.lua.eval("#(MOCK.undo or {})")
s.idle(3)
check("...the score shown as before, nothing written in the project, no undo step", before == after and s.lua.eval(VIEW) == before[0], (before, after))
same = []
for name, tracks in (("Violin", "0"), ("Piano", "2, 3"), ("AB", "6")):
    s.lua.execute(f'MOCK.PV.act("show_part", {{ tracks = {{ {tracks} }} }})')
    s.idle(3)
    export(s, f"{here}/One by one|svg")
    export(s, f"{here}/One by one|musicxml")
    one = {p.stem.replace("One by one", f"Every - {name}"): p.read_text(encoding="utf-8") for p in folder.glob("One by one*.svg")}
    same.append(one and all(svgs.get(k) == v for k, v in one.items()) and (folder / "One by one.musicxml").read_text(encoding="utf-8") == xml[f"Every - {name}"])
    if name == "Piano":                                         # (from a part: the others all the same)
        export(s, f"{here}/From piano|svg", 'MOCK.ribbon("export_parts")')
        same.append(all((folder / f"{k.replace('Every', 'From piano')}.svg").read_text(encoding="utf-8") == v for k, v in svgs.items()))
    for p in folder.glob("One by one*"):
        p.unlink()
check("...each the same as that part shown and exported, from the score or from a part", same == [True] * 4, same)
s = session(MAC + PARTS)
s.lua.execute("""MOCK.pages_made = 1; MOCK.all = {}
local one = reaper.ScoreEditor_Export
function reaper.ScoreEditor_Export(list, out, fmt, dpi) one(list, out, fmt, dpi); MOCK.all[#MOCK.all + 1] = out; return out:find("Piano") and MOCK.no_piano and 0 or 1 end""")
got = export(s, f"{here}/Mac|pdf", 'MOCK.ribbon("export_parts")'), sorted(to_py(s.lua.eval("MOCK.all")))
check("...PDFs with the macOS extension, the lists let go", got == ((None, f"Exported: 4 parts: {here}/Mac - Violin.pdf ..."), sorted(f"{here}/Mac - {n}.pdf" for n in NAMES))
      and not list(folder.glob("*.scorelist.txt")), got)
s.lua.execute("MOCK.no_piano = true")
got = export(s, f"{here}/Mac|pdf", 'MOCK.ribbon("export_parts")')
check("...one that couldn't be written: named", got[1] == f"Exported: 3 parts: {here}/Mac - Violin.pdf ...\nNot exported: Piano (could the file be written?)", got)
got = export(s, f"{here}/none/Mac|svg", 'MOCK.ribbon("export_parts")')
check("...a folder that isn't there: none written, said", (got[1] or "").startswith("Not exported: Violin, Piano, violin 2, AB ("), got)

s = Session("MOCK.setup({}, {})\n")
s.idle(3)
s.lua.execute(CAPTURE)
got = export(s, f"{here}/Six|svg")
check("no score shown: Export greyed out, nothing done", got == (None, None) and s.lua.eval("MOCK.last_input == nil"), got)
got = export(s, f"{here}/Six|svg", "MOCK.PV.RUN.export()")
check("...asked for all the same: a notice, nothing typed", got == (None, "There is no score to export.") and s.lua.eval("MOCK.last_input == nil") and not list(folder.glob("Six*")), got)

print("FAILS:", fails)
sys.exit(1 if fails else 0)
