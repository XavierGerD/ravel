"""Bars added or removed outside the editor (ROADMAP 71): the repeats, the keys and the breaks move with the
music, and what's kept by time (clefs, 8va lines, lyrics, slurs, markings moved or hidden, tempo texts), no undo step of the editor's; undone and redone in REAPER, back and forth. And the editor's own bar.

usage: python tests/test_moved_bars.py"""
import sys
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


# eight bars of two seconds, an item each four bars; an oboe with the last four
SETUP = """local function item(at, n)
  local notes = {}
  for b = 0, n - 1 do notes[#notes + 1] = { b * 3840, (b + 1) * 3840, 72 + b, false, 100, 0 } end
  return { pos = at * 2, len = n * 2, notes = notes, ccs = {} }
end
MOCK.setup({ { name = "Flute", items = { item(0, 4), item(4, 4) } }, { name = "Oboe", items = { item(4, 4) } } }, { 1 })
MOCK.ext["ScoreEditor/no_smooth"] = "1"; MOCK.ext["ScoreEditor/page"] = "1"
MOCK.projext["ScoreEditor/keys"] = "2:1;5:-2"; MOCK.projext["ScoreEditor/breaks"] = "5:line"
-- (every item from t on moved by d seconds, as REAPER does it: a step of its own, the state's count moved)
function SHIFT(t, d, but)
  for i, tr in ipairs(MOCK.tracks) do for _, it in ipairs(tr.items) do if it.pos >= t - 1e-9 and i ~= but then it.pos = it.pos + d end end end
  MOCK.state_count = (MOCK.state_count or 1) + 1
end
"""


def session(more=""):
    s = Session(SETUP + more)
    s.idle(3)
    s.lua.execute("""for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end
      if n == "PV" then MOCK.PV = v elseif n == "st" then MOCK.ST = v end end""")
    s.frame('MOCK.PV.act("repeat_sign", { what = "both", m1 = 4, m2 = 5 })')
    s.idle(2)
    return s


def proj(s, k):
    return s.lua.eval(f'MOCK.projext["ScoreEditor/{k}"]') or ""


def kept(s):
    return proj(s, "repeats"), proj(s, "keys"), proj(s, "breaks")


def undos(s):
    return [u.replace("Score Editor: ", "") for u in to_py(s.mock.undo) or []]


def shift(s, *a):
    s.lua.execute(f"MOCK.ST.notice = nil; SHIFT({', '.join(map(str, a))})")
    s.idle(3)
    return s.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text or ''")


s = session()
was, steps = kept(s), undos(s)
check("to start with", was == ("4:start;5:end2;", "2:1;5:-2", "5:line") and proj(s, "bar_places") != "", (was, proj(s, "bar_places")))
said = shift(s, 8, 4)
now = ("6:start;7:end2;", "2:1;7:-2", "7:line")
check("two bars put in before bar 5 in REAPER: what's after them two bars on, said", kept(s) == now
      and said == "2 bars added outside the editor: the repeats, keys and layout moved with the music.", (kept(s), said))
signs = to_py(s.lua.eval("(function() local o = {} for _, m in ipairs(require('score_query').marks(MOCK.ST.layout, {})) do if m.kind == 'repeat' then o[#o + 1] = m.name .. ' ' .. m.bar end end return o end)()"))
check("...drawn there", signs == ["start 6", "end 7"], signs)
check("...no undo step made of it, the mirror kept", undos(s) == steps and "6:start;7:end2;" in s.lua.eval('MOCK.master.ext["P_EXT:ScoreEditor.layout_state"]'), undos(s))
said = shift(s, 12, -4)
check("undone in REAPER, the items alone back: as they were, nothing said", kept(s) == was and said == "", (kept(s), said))
said = shift(s, 8, 4)
check("...redone", kept(s) == now and said == "", (kept(s), said))
s.idle(5)
check("...and nothing more after it", kept(s) == now and undos(s) == steps, kept(s))
said = shift(s, 12, 0.5)
check("a beat more: not a bar, nothing moved", kept(s) == now and said == "", (kept(s), said))
said = shift(s, 12, 1.5)
check("...the rest of it: one bar", kept(s) == ("7:start;8:end2;", "2:1;8:-2", "8:line") and said.startswith("1 bar added outside"), (kept(s), said))
said = shift(s, 14, 2, 2)
check("one track's item moved alone: nothing moved", kept(s) == ("7:start;8:end2;", "2:1;8:-2", "8:line") and said == "", (kept(s), said))

# bars 5 and 6 taken out: each item there cut, its rest moved back, a take of its own with its MIDI's start before it
CUT = """MOCK.ST.notice = nil
for _, tr in ipairs(MOCK.tracks) do
  local it = tr.items[#tr.items]
  tr.was = tr.was or it.take.guid
  it.len, it.soffs, it.take.guid = %s
end
MOCK.state_count = MOCK.state_count + 1"""
s = session()
s.lua.execute(CUT % '4, 8, "{cut-" .. tr.name .. "}"')
s.idle(3)
said = s.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text or ''")
check("two bars taken out with the repeat on them: it's gone, the key after them stays, said", kept(s) == ("", "2:1;4:-2", "")
      and said == "2 bars removed outside the editor: the repeats, keys and layout moved with the music.", (kept(s), said))
s.lua.execute(CUT % "8, nil, tr.was")
s.idle(3)
check("...undone in REAPER, the items alone back: the repeat back with its bars", kept(s) == was, kept(s))
s.lua.execute(CUT % "4, nil, tr.was")
s.idle(3)
check("the last items' ends trimmed: nothing moved", kept(s) == was, kept(s))

s = session()
n = len(undos(s))
s.frame('require("score.editor").bars({ op = "clear" }); reaper.SetEditCurPos(6.5, false, false)')
s.idle()
s.frame('MOCK.PV.act("insert_bar")')
s.idle(3)
got = kept(s), undos(s)[n:], s.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text")
check("the editor's own bar put in after bar 4: moved in its step, not a second time", got == (("5:start;6:end2;", "2:1;6:-2", "6:line"), ["insert bar"], None), got)

# what's kept by time: on the flute's track, in its takes, in the project (quarter notes: 4 a bar; the takes' by their MIDI's ticks)
OF_TRACK = {"clefs": ("4:bass;17:alto", "4:bass;25:alto"), "ottava_upper": ("12:20:1;", "12:28:1;"), "lyrics": ("8\t\tla\n16\t-\tlu\n", "8\t\tla\n24\t-\tlu\n"),
            "slurs": ("16:0,0,0,0,1.5,0,0,0", "24:0,0,0,0,1.5,0,0,0"), "slurs_flip": ("8 20", "8 28"), "marks_dy": ("dyn:15360:p=2;", "dyn:23040:p=2;"),
            "pins_text": ("15.99895833", "23.99895833"), "dynamics_staff": ("3840;15360:2;", "3840;23040:2;")}
OF_TAKE = {"ottava": ("3840:7680:-1;11520:19200:1;", "3840:7680:-1;11520:26880:1;")}       # (the first item's: its second line goes on into the next)
OF_PROJECT = {"tempo_text": ("rubato:4.000000:4.000000:1.0000;rubato:18.000000:18.000000:1.0000;", "rubato:4.000000:4.000000:1.0000;rubato:26.000000:26.000000:1.0000;"),
              "hidden_marks": ("dyn|p|15360|x\nslur||3840|x", "dyn|p|23040|x\nslur||3840|x")}
PLACES = """function STATE()
  local o, tr = {}, MOCK.tracks[1]
  local function copy(t) local c = {} for k, v in pairs(t or {}) do c[k] = v end return c end
  o.tracks, o.takes, o.at, o.master = {}, {}, {}, copy(MOCK.master and MOCK.master.ext)
  for i, t in ipairs(MOCK.tracks) do
    o.tracks[i], o.takes[i], o.at[i] = copy(t.ext), {}, {}
    for k, it in ipairs(t.items) do o.takes[i][k], o.at[i][k] = copy(it.take.ext), it.pos end
  end
  return o
end
-- (as REAPER's undo has a state back: the items, the tracks and the master with what they keep; not the project's data)
function BACK(o, items)
  MOCK.master.ext = o.master
  for i, t in ipairs(MOCK.tracks) do
    t.ext = o.tracks[i]
    for k, it in ipairs(t.items) do it.take.ext = o.takes[i][k]; if items then it.pos = o.at[i][k] end end
  end
  MOCK.state_count = MOCK.state_count + 1
end
"""


def by_time():
    s = session(f'MOCK.projext["ScoreEditor/hidden_marks"] = {lua(OF_PROJECT["hidden_marks"][0])}\n')      # (there from the start: in the layout's mirror)
    put = "".join(f'MOCK.tracks[1].ext["P_EXT:ScoreEditor.{k}"] = {lua(v[0])}\n' for k, v in OF_TRACK.items())
    put += "local tk = MOCK.tracks[1].items[1].take; tk.ext = tk.ext or {}\n" + "".join(f'tk.ext["P_EXT:ScoreEditor.{k}"] = {lua(v[0])}\n' for k, v in OF_TAKE.items())
    put += "".join(f'MOCK.projext["ScoreEditor/{k}"] = {lua(v[0])}\n' for k, v in OF_PROJECT.items())
    s.lua.execute(PLACES + put + "MOCK.state_count = MOCK.state_count + 1")
    s.idle(3)
    return s


def lua(v):
    return '"' + v.replace("\n", "\\n").replace("\t", "\\t") + '"'


def off(s, n):
    """what isn't as it should be: 0 as at first, 1 moved two bars on"""
    out = {}
    for where, names in [("MOCK.tracks[1].ext", OF_TRACK), ("MOCK.tracks[1].items[1].take.ext", OF_TAKE)]:
        for k, v in names.items():
            out[k] = (s.lua.eval(f'{where}["P_EXT:ScoreEditor.{k}"]') or "", v[n])
    for k, v in OF_PROJECT.items():
        out[k] = (proj(s, k), v[n])
    return {k: v for k, v in out.items() if v[0] != v[1]}


s = by_time()
steps = undos(s)
s.lua.execute("AT0 = STATE()")
check("kept by time, as it was", not off(s, 0), off(s, 0))
s.lua.execute("MOCK.ST.notice = nil; SHIFT(8, 4); AT1, AT2 = STATE(), STATE()")                 # (AT1: as REAPER's own step has it, before the editor's look)
s.idle(3)
said = s.lua.eval("MOCK.ST.notice and MOCK.ST.notice.text or ''")
check("two bars put in: what's kept by time moved, an 8va line over them goes on", not off(s, 1), off(s, 1))
check("...said, no undo step", said == "2 bars added outside the editor: the repeats, keys, markings and layout moved with the music." and undos(s) == steps, (said, undos(s)))
s.lua.execute("BACK(AT0, true)")
s.idle(3)
check("undone in REAPER, the tracks, takes and layout had back by it: the rest back too, nothing twice", not off(s, 0) and kept(s) == was, (off(s, 0), kept(s)))
s.lua.execute("BACK(AT1, true)")
s.idle(3)
check("redone", not off(s, 1) and kept(s) == now, (off(s, 1), kept(s)))
s.lua.execute("BACK(AT2)")
s.idle(3)
check("a later step undone (REAPER's step before it hasn't the editor's moves): moved again", not off(s, 1) and kept(s) == now, (off(s, 1), kept(s)))
shift(s, 12, -4)
check("the items alone moved back: as it was", not off(s, 0) and kept(s) == was, (off(s, 0), kept(s)))
said = shift(s, 14, 2, 2)
check("one item moved alone: nothing moved", not off(s, 0) and said == "", (off(s, 0), said))

s = by_time()                                                  # (bars 5 and 6 taken out)
s.lua.execute("""MOCK.tracks[1].items[2].take.ext = { ["P_EXT:ScoreEditor.clefs_lower"] = "0:bass;3840:tenor;9600:alto;" }
MOCK.state_count = MOCK.state_count + 1""")
s.idle(2)
s.lua.execute(CUT % '4, 8, "{cut-" .. tr.name .. "}"')
s.idle(3)
got = {k: s.lua.eval(f'MOCK.tracks[1].ext["P_EXT:ScoreEditor.{k}"]') or "" for k in OF_TRACK}
check("two bars taken out: what was on them gone, the last clef there and an 8va line through them after them", got == {
    "clefs": "4:bass;16:alto", "ottava_upper": "12:16:1;", "lyrics": "8\t\tla\n", "slurs": "", "slurs_flip": "8", "marks_dy": "", "pins_text": "",
    "dynamics_staff": "3840;"}, got)
got = s.lua.eval('MOCK.tracks[1].items[2].take.ext["P_EXT:ScoreEditor.clefs_lower"]'), s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.ottava"]')
check("...in the takes: the clef cut off at the start of what's left, the line as far as the place", got == ("0:bass;3840:tenor;9600:alto;7680:tenor;", "3840:7680:-1;11520:15360:1;"), got)
check("...in the project", (proj(s, "tempo_text"), proj(s, "hidden_marks")) == ("rubato:4.000000:4.000000:1.0000;", "slur||3840|x"), (proj(s, "tempo_text"), proj(s, "hidden_marks")))
s.lua.execute(CUT % "8, nil, tr.was")
s.idle(3)
check("...the items alone back: all of it back", not off(s, 0), off(s, 0))

s = by_time()
n = len(undos(s))
s.frame('require("score.editor").bars({ op = "clear" }); reaper.SetEditCurPos(6.5, false, false)')
s.idle()
s.lua.execute("AT0 = STATE()")
s.frame('MOCK.PV.act("insert_bar")')
s.idle(3)
got = s.lua.eval('MOCK.tracks[1].ext["P_EXT:ScoreEditor.lyrics"]'), s.lua.eval('MOCK.tracks[1].items[1].take.ext["P_EXT:ScoreEditor.ottava"]'), proj(s, "tempo_text"), undos(s)[n:]
check("the editor's own bar: what's kept by time moved in its step", got == ("8\t\tla\n20\t-\tlu\n", "3840:7680:-1;11520:23040:1;",
      "rubato:4.000000:4.000000:1.0000;rubato:22.000000:22.000000:1.0000;", ["insert bar"]), got)
s.lua.execute("BACK(AT0, true)")
s.idle(3)
check("...undone", not off(s, 0) and kept(s) == was, (off(s, 0), kept(s)))

s = Session(SETUP.replace('MOCK.projext["ScoreEditor/keys"] = "2:1;5:-2"; MOCK.projext["ScoreEditor/breaks"] = "5:line"', ""))
s.idle(3)
check("nothing kept by bar: where the items are isn't either", proj(s, "bar_places") == "", proj(s, "bar_places"))

print("FAILS:", fails)
sys.exit(1 if fails else 0)
