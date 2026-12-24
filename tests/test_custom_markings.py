"""Custom technique/marking dictionary persistence, playback mappings, and editing."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from luaenv import to_py  # noqa: E402
from test_editing import menu_cap, SETUP, Session, toolbar_button  # noqa: E402

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


def right_click(session, xy, choice):
    session.lua.execute(f"MOCK.menu_choice = {choice}")
    session.frame(f"gfx.mouse_x, gfx.mouse_y = {xy[0]:.2f}, {xy[1]:.2f}; gfx.mouse_cap = 2")
    session.frame("gfx.mouse_cap = 0")
    session.idle()
    return session.mock.last_menu or ""


def menu_id(menu, header, label):
    number, inside = 0, False
    for part in menu.split("|"):
        if part.startswith(">"):
            inside = part[1:].startswith(header)
            continue
        if not part:
            continue
        number += 1
        if inside and part.lstrip("<!#") == label:
            return number
        if part.startswith("<"):
            inside = False


def item_id(menu, label):
    number = 0
    for part in menu.split("|"):
        if not part or part.startswith(">"):
            continue
        number += 1
        if part.lstrip("<!#") == label:
            return number


def drawn_texts(session):
    """the texts drawn in a frame (gfx's, or the native view's read back)"""
    session.idle()
    session.frame("MOCK.record_frame = MOCK.frames + 1; MOCK.ops = {}; gfx.h = gfx.h + 1")
    return {o["s"] for o in to_py(session.mock.ops) or [] if o["op"] == "text"}


def delete_text(session, tick):
    """the text at a tick selected and deleted, as its menu does"""
    session.idle(3)
    session.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                        'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    session.lua.execute(f"""for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {{}})) do
        if m.kind == "text" and m.tick == {tick} then MOCK.ST.sel_mark = m end end
      MOCK.PV.act("delete_mark")""")


CAPTURE = ('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
           'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')


def main():
    session = Session(SETUP)
    session.idle(3)
    session.lua.execute(CAPTURE + """; local S = require("score_reads")
      local take = MOCK.tracks[1].items[1].take
      for i = 0, 2 do reaper.MIDI_SetNote(take, i, true, nil, nil, nil, nil, nil, nil, true) end
      MOCK.PV.act("custom", { text = "sempre | 50% leggiero – très", effect = "none" })
      CUSTOM_MARKS = S.custom_marks(take)""")
    marks = to_py(session.lua.eval("CUSTOM_MARKS")) or []
    check("custom marking text round-trips delimiters, percent signs, and UTF-8",
          len(marks) == 3 and all(m["text"] == "sempre | 50% leggiero – très" for m in marks), marks)
    session.idle(3)
    check("custom marking is rendered above the note",
          "sempre | 50% leggiero – très" in drawn_texts(session))

    session.frame("""MOCK.PV.act("copy")
      for _, n in ipairs(MOCK.tracks[1].items[1].notes) do n[4] = false end
      MOCK.ST.input, MOCK.ST.caret, MOCK.ST.caret_staff = true, 3840, 1
      MOCK.PV.act("paste"); MOCK.ST.input = false
      CUSTOM_MARKS = require("score_reads").custom_marks(MOCK.tracks[1].items[1].take)""")
    marks = to_py(session.lua.eval("CUSTOM_MARKS")) or []
    check("copy/paste preserves custom marking text and its note anchors",
          sorted(round(mark["ppq"]) for mark in marks) == [0, 960, 1920, 3840, 4800, 5760]
          and all(mark["text"] == "sempre | 50% leggiero – très" for mark in marks), marks)

    delete_text(session, 0)
    session.lua.execute('CUSTOM_MARKS = require("score_reads").custom_marks(MOCK.tracks[1].items[1].take)')
    marks = to_py(session.lua.eval("CUSTOM_MARKS")) or []     # (dragged to another note: test_editor_state.py)
    check("custom markings can be deleted",
          sorted(round(mark["ppq"]) for mark in marks) == [960, 1920, 3840, 4800, 5760], marks)

    session = Session(SETUP + 'MOCK.projext["ScoreEditor/custom_markings"] = '
                      '"sempre%20staccato%20e%20leggiero|staccato\\npizzicato|pizzicato"')
    first = session.heads()[0]
    menu = right_click(session, first, 0)
    choice = menu_id(menu, "Custom marking", "Custom: sempre staccato e leggiero")
    right_click(session, first, choice or 0)
    second = session.heads()[1]
    menu = right_click(session, second, 0)
    choice = menu_id(menu, "Custom marking", "Custom: pizzicato")
    right_click(session, second, choice or 0)
    marks = to_py(session.lua.eval(
        'require("score_reads").custom_marks(MOCK.tracks[1].items[1].take)')) or []
    check("dictionary selection applies articulation and technique effects to their notes",
          [cc[2] for cc in session.ccs(15)] == [3]            # (a staccato text stays on until a Legato: 173)
          and [cc[2] for cc in session.ccs(18)] == [12]
          and sorted(mark["text"] for mark in marks) == ["pizzicato", "sempre staccato e leggiero"]
          and {mark["effect"] for mark in marks} == {"pizzicato", "staccato"},
          (session.ccs(15), session.ccs(18), marks))

    session = Session(SETUP + 'MOCK.projext["ScoreEditor/custom_markings"] = "sempre%20fp|fp"')
    target = session.heads()[1]
    menu = right_click(session, target, 0)
    choice = menu_id(menu, "Custom marking", "Custom: sempre fp")
    right_click(session, target, choice or 0)
    session.idle()
    model = session.lua.eval("""(function()                -- (the core's markings: its layout's)
      local st
      for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; if n == "st" then st = v end end
      local Q = require("score_query")
      local d, t = Q.marks(st.layout, { kinds = { dyn = true } }), Q.marks(st.layout, { kinds = { text = true } })
      return { dynamics = #d, texts = #t, text = t[1] and (t[1].label or t[1].name) }
    end)()""")
    model = to_py(model)
    check("mapped fp is drawn as custom text, without duplicate generated dynamics",
          [cc[2] for cc in session.ccs(11)] == [127, 127, 49]
          and model == {"dynamics": 0, "texts": 1, "text": "sempre fp"},
          (session.ccs(11), model))

    session = Session(SETUP)
    session.frame(toolbar_button(session, "Score ") + "MOCK.menu_choice = 0; " + menu_cap(session))
    session.frame("gfx.mouse_cap = 0")
    session.idle()
    score_menu = session.mock.last_menu or ""
    choice = item_id(score_menu, "Technique and marking dictionary...")
    session.lua.execute('MOCK.user_input = "largo | senza"')
    # (the menus answered in turn, gfx.showmenu's or the native view's: MOCK.menu_answer)
    session.lua.execute(f"MOCK.menu_choices = {{ {choice}, 1, 1 }}")
    session.frame(toolbar_button(session, "Score ") + menu_cap(session))
    session.frame("gfx.mouse_cap = 0")
    session.idle()
    session.lua.execute("MOCK.menu_choices = nil")
    saved = session.lua.eval('MOCK.projext["ScoreEditor/custom_markings"]')
    check("dictionary editor saves escaped free-form text with no playback effect",
          saved == "largo %7C senza|none", saved)
    menu = right_click(session, session.heads()[1], 0)
    check("saved dictionary entry is available from the note menu",
          menu_id(menu, "Custom marking", "Custom: largo / senza") is not None, menu)
    length_texts()
    lane_texts()
    fingered_tremolos()
    print("FAILS:", fails)
    return 1 if fails else 0


LENGTH_LUA = CAPTURE + """
TAKE, TRACK = MOCK.tracks[1].items[1].take, MOCK.tracks[1]
function SEL(...)
  local _, count = reaper.MIDI_CountEvts(TAKE)
  for i = 0, count - 1 do reaper.MIDI_SetNote(TAKE, i, false, nil, nil, nil, nil, nil, nil, true) end
  for _, i in ipairs({ ... }) do reaper.MIDI_SetNote(TAKE, i, true, nil, nil, nil, nil, nil, nil, true) end
end
function PLAYED()                        -- each note's start and played length
  local out, _, count = {}, reaper.MIDI_CountEvts(TAKE)
  for i = 0, count - 1 do
    local _, _, _, s, e = reaper.MIDI_GetNote(TAKE, i)
    out[#out + 1] = { s, e - s }
  end
  return out
end
"""


def length_texts():
    """A staccato written as text: no dots, its effect on until a legato marking (or another)."""
    s = Session(SETUP)
    s.idle(3)
    s.lua.execute(LENGTH_LUA)

    def dots():
        s.idle(3)
        s.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                      'if n == "st" then MOCK.ST = v end end')
        return sorted(to_py(s.lua.eval("""(function() local o = {}
            for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do
              if m.kind == "artic" and (m.name == "staccato" or m.name == "staccatissimo") then o[#o + 1] = m.tick end
            end
            return o end)()""")) or [])

    def played():
        return [(round(a), round(b)) for a, b in (to_py(s.lua.eval("PLAYED()")) or [])]

    def lane():
        return sorted((round(c[0]), c[2]) for c in s.ccs(15))

    s.lua.execute('SEL(0, 1); MOCK.PV.act("custom", { text = "sempre stacc.", effect = "staccato" })')
    marks = to_py(s.lua.eval('require("score_reads").custom_marks(TAKE)')) or []
    check("a staccato text goes on the first selected note only",
          [(round(m["ppq"]), m["text"], m["effect"]) for m in marks] == [(0, "sempre stacc.", "staccato")], marks)
    check("a staccato text makes every note after it play staccato, drawn without dots",
          lane() == [(0, 3)] and all(b == 480 for _, b in played()) and dots() == [],
          (lane(), played(), dots()))
    check("the staccato text is drawn", "sempre stacc." in drawn_texts(s))

    s.lua.execute('SEL(2); MOCK.PV.act("artic", { name = "staccato", states = { { 15, 3 } } })')
    check("a dot written under a staccato text is drawn (and only that one)",
          dots() == [1920] and played()[2] == (1920, 480), (dots(), played()))

    s.lua.execute('SEL(5); MOCK.PV.act("custom", { text = "legato", effect = "legato" })')
    check("a legato marking ends the staccato text: the notes after it play their whole value",
          [b for _, b in played()] == [480] * 5 + [960] * 3 and dots() == [1920] and lane()[-1] == (4799, 0),
          (played(), dots(), lane()))

    s.lua.execute('SEL(6); MOCK.PV.act("artic", { name = "staccato", states = { { 15, 3 } } })')
    check("after the legato marking a staccato note shows its dot as usual",
          dots() == [1920, 5760] and played()[6] == (5760, 480), (dots(), played()))

    s.lua.execute('MOCK.ST.caret, MOCK.ST.caret_staff, MOCK.ST.last_pitch = 960, 1, 60; MOCK.PV.act("letter", { letter = "c" })')
    new = [p for p in played() if p[0] == 960]
    check("a note written inside the staccato text plays staccato, without a dot",
          new == [(960, 480)] and dots() == [1920, 5760], (played(), dots()))

    delete_text(s, 4800)
    check("deleting the legato marking: the staccato text runs on (the dot written after it stays)",
          [b for _, b in played()] == [480] * 8 and dots() == [1920, 5760], (played(), dots(), lane()))

    delete_text(s, 0)
    check("deleting the staccato text: its notes play their whole value, the written dots stay",
          [b for _, b in played()] == [960, 960, 480, 960, 960, 960, 480, 960] and dots() == [1920, 5760],
          (played(), dots(), lane()))

    # dragged to another note: the notes before it there play their whole value again
    s = Session(SETUP)
    s.idle(3)
    s.lua.execute(LENGTH_LUA)
    s.lua.execute('SEL(0); MOCK.PV.act("custom", { text = "stacc.", effect = "staccato" })')
    s.idle(3)
    s.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                  'if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end end')
    x, y, x2 = to_py(s.lua.eval("""(function()               -- (the text, and the note of bar 2 it goes to)
      local Q, lay = require("score_query"), MOCK.ST.layout
      local h = Q.notes(lay, { tick = 3840 })[1]
      for _, m in ipairs(Q.marks(lay, {})) do
        if m.label == "stacc." then
          local x, y = require("score_where").mark_screen_of(m, (m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2)
          return { x, y, (require("score_where").mark_screen_of(m, (h.x1 + h.x2) / 2, h.y1)) }
        end
      end
    end)()"""))
    s.frame(f"gfx.mouse_x, gfx.mouse_y = {x:.2f}, {y:.2f}; gfx.mouse_cap = 1")
    for k in range(1, 5):
        s.frame(f"gfx.mouse_x = {x + (x2 - x) * k / 4:.2f}")
    s.frame("gfx.mouse_cap = 0")
    s.idle()
    marks = to_py(s.lua.eval('require("score_reads").custom_marks(TAKE)')) or []
    check("a staccato text dragged to another note takes its effect there",
          [b for _, b in played()] == [960] * 4 + [480] * 4 and dots() == []
          and [(round(m["ppq"]), m["pitch"]) for m in marks] == [(3840, 79)], (played(), dots(), marks, lane()))


def lane_texts():
    """Tenuto, accent and marcato written as text: as a staccato text, each kind on its own, until another of
    its kind or an Ordinary."""
    def start():
        s = Session(SETUP)
        s.idle(3)
        s.lua.execute(LENGTH_LUA)
        return s

    def signs(s, name):                                     # the notes (by number) drawn with that sign
        s.idle(3)
        s.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                      'if n == "st" then MOCK.ST = v end end')
        return sorted(round(t / 960) for t in to_py(s.lua.eval("""(function() local o = {}
            for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do
              if m.kind == "artic" and m.name == "%s" then o[#o + 1] = m.tick end
            end
            return o end)()""" % name)) or [])

    def state(s, cc):                                       # what each of the 8 notes plays with
        lane = sorted((c[0], c[2]) for c in s.ccs(cc))
        return [([0] + [v for p, v in lane if p <= i * 960 + 2])[-1] for i in range(8)]

    def text(s, note, words, effect):
        s.lua.execute(f'SEL({note}); MOCK.PV.act("custom", {{ text = "{words}", effect = "{effect}" }})')

    def sign(s, note, name, cc, v):
        s.lua.execute(f'SEL({note}); MOCK.PV.act("artic", {{ name = "{name}", states = {{ {{ {cc}, {v} }} }} }})')

    for effect, cc, v in (("tenuto", 24, 1), ("accent", 25, 8), ("marcato", 25, 9)):
        s = start()
        text(s, 2, "sempre", effect)
        got = [state(s, cc), signs(s, effect), "sempre" in drawn_texts(s)]
        check(f"{effect} as text: its note and every one after it play so, drawn without the sign",
              got == [[0, 0] + [v] * 6, [], True], got)
        sign(s, 4, effect, cc, v)
        got = [state(s, cc), signs(s, effect)]
        check(f"...{effect} written on a note there by hand: drawn on that one", got == [[0, 0] + [v] * 6, [4]], got)
        text(s, 6, "ord.", "ordinary")
        got = [state(s, cc), signs(s, effect)]
        check("...an Ordinary ends it", got == [[0, 0] + [v] * 4 + [0, 0], [4]], got)
        sign(s, 7, effect, cc, v)
        got = [state(s, cc), signs(s, effect)]
        check("...the sign on a note after that: drawn as usual", got == [[0, 0] + [v] * 4 + [0, v], [4, 7]], got)
        s.lua.execute('MOCK.ST.caret, MOCK.ST.caret_staff, MOCK.ST.last_pitch = 2880, 1, 60; MOCK.PV.act("letter", { letter = "c" })')
        got = [state(s, cc), signs(s, effect)]
        check("...a note written inside it plays so, without the sign", got == [[0, 0] + [v] * 4 + [0, v], [4, 7]], got)
        delete_text(s, 5760)
        got = [state(s, cc), signs(s, effect)]
        check("...the Ordinary deleted: it runs on (the signs written stay)", got == [[0, 0] + [v] * 6, [4, 7]], got)
        delete_text(s, 1920)
        got = [state(s, cc), signs(s, effect)]
        check("...the text deleted: the signs written stay, alone", got == [[0, 0, 0, 0, v, 0, 0, v], [4, 7]], got)

    s = start()                                             # each kind on its own
    text(s, 0, "stacc.", "staccato"); text(s, 1, "accentato", "accent"); text(s, 2, "ten.", "tenuto")
    text(s, 4, "legato", "legato"); text(s, 5, "marcato", "marcato"); text(s, 6, "ord.", "ordinary")
    got = [state(s, cc) for cc in (15, 24, 25)]
    check("texts of three kinds side by side: a Legato ends the staccato alone, a Marcato takes the accent's place, an Ordinary ends them all",
          got == [[3] * 4 + [0] * 4, [0, 0] + [1] * 4 + [0, 0], [0] + [8] * 4 + [9, 0, 0]] and not signs(s, "accent") + signs(s, "marcato"), got)
    lengths = [b for _, b in to_py(s.lua.eval("PLAYED()"))]
    check("...only the staccato shortens its notes", lengths == [480] * 4 + [960] * 4, lengths)
    text(s, 6, "tutti acc.", "accent")                      # on the Ordinary's own note
    marks = sorted(m["text"] for m in to_py(s.lua.eval('require("score_reads").custom_marks(TAKE)')) if round(m["ppq"]) == 5760)
    got = [state(s, cc)[6:] for cc in (15, 24, 25)]
    check("an accent text on the Ordinary's note: both there, only accents after it", marks == ["ord.", "tutti acc."] and got == [[0, 0], [0, 0], [8, 8]], (marks, got))
    before = [state(s, cc) for cc in (15, 24, 25)]
    n = s.lua.eval("#MOCK.undo")
    text(s, 3, "ord.", "ordinary")
    check("...one undo step for a text of several kinds", s.lua.eval("#MOCK.undo") == n + 1, s.lua.eval("#MOCK.undo") - n)
    s.lua.execute('SEL(5); MOCK.PV.act("artic", { name = "clear articulations", states = { { 15, 0 }, { 24, 0 }, { 25, 0 } } })')
    got = [state(s, 25), signs(s, "marcato")]
    check("articulations cleared on a note under a text: that note alone plain", got == [[0, 8, 8, 0, 0, 0, 8, 8], []], (got, before))


def fingered_tremolos():
    """A tremolo between two notes: kept on the first (CC102 4 to 6), both written twice as long; one undo step.
    Its notes are written in the MIDI (the profile's Repeated notes): the notes here are the first at each quarter."""
    # (the notation lanes on and Sample's profile, as in REAPER)
    s = Session(SETUP + '''
MOCK.ext["ScoreEditor/notation_lanes"] = "1"; MOCK.tracks[1].ext["P_EXT:ScoreEditor.midi_profile"] = "Sample"''')
    s.idle(3)
    s.lua.execute(LENGTH_LUA)

    def fingered():                                         # the tremolos drawn: (note, how many strokes)
        s.idle(3)
        s.lua.execute('for i = 1, 255 do local n, v = debug.getupvalue(MOCK.deferred, i); if not n then break end; '
                      'if n == "st" then MOCK.ST = v end end')
        return sorted(round(t / 960) for t in to_py(s.lua.eval("""(function() local o = {}
            for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do
              if m.kind == "artic" and m.name == "tremolo" then o[#o + 1] = m.tick end
            end
            return o end)()""")) or [])

    def lane():
        kept = s.lua.eval("MOCK.tracks[1].items[1].take.ext['P_EXT:ScoreEditor.lanes']") or ""
        ev = sorted((int(e[2]), int(e[3])) for e in (w.split(":") for w in kept.split() if w.startswith("102:")))
        ev = ev or sorted((c[0], c[2]) for c in s.ccs(102))    # (the notation lanes off: in the MIDI)
        return [([0] + [v for p, v in ev if p <= i * 960 + 2])[-1] for i in range(8)]

    def pick(*notes):
        s.lua.execute("for _, n in ipairs(MOCK.tracks[1].items[1].notes) do n[4] = false; "
                      + " ".join(f"if n[1] == {n * 960} then n[4] = true end;" for n in notes) + " end")
        s.idle(3)

    def trem(v, *notes):
        pick(*notes)
        s.lua.execute(f'MOCK.PV.act("artic", {{ name = "tremolo", states = {{ {{ 102, {v} }} }} }})')
        s.idle(2)

    def chosen():
        return [n[0] / 960 for n in to_py(s.lua.eval("MOCK.tracks[1].items[1].notes")) if n[3]]

    def first():                                            # the pitch at each quarter
        at = {n[0]: n[2] for n in to_py(s.lua.eval("MOCK.tracks[1].items[1].notes"))}
        return [at.get(i * 960) for i in range(8)]

    notes = to_py(s.lua.eval("MOCK.tracks[1].items[1].notes"))
    n = s.lua.eval("#MOCK.undo")
    trem(6, 0, 1)
    got = [lane(), fingered(), chosen(), s.lua.eval("#MOCK.undo") - n]
    check("Fingered tremolo on two notes: kept on the first, drawn once, both still selected, one undo step",
          got == [[6, 0, 0, 0, 0, 0, 0, 0], [0], [0, 1], 1], got)
    now = to_py(s.lua.eval("MOCK.tracks[1].items[1].notes"))
    under = [x[2] for x in now if x[0] < 960]
    check("...played: the two in turn, the notes at their places as they were, none of it left to a controller",
          first() == [x[2] for x in notes] and len(under) > 4 and under == [(72, 74)[k % 2] for k in range(len(under))]
          and not any(s.ccs(k) for k in (102, *range(104, 110))), now)
    trem(5, 2)
    check("...on one note: with the one after it", [lane(), fingered(), chosen()] == [[6, 0, 5, 0, 0, 0, 0, 0], [0, 2], [2]], (lane(), fingered(), chosen()))
    trem(4, 4, 5, 6, 7)
    check("...on four notes: two pairs", [lane(), fingered()] == [[6, 0, 5, 0, 4, 0, 4, 0], [0, 2, 4, 6]], (lane(), fingered()))
    trem(0, 1)
    check("None on a pair's second note: gone", [lane(), fingered()] == [[0, 0, 5, 0, 4, 0, 4, 0], [2, 4, 6]], (lane(), fingered()))
    trem(2, 3)
    check("...an ordinary tremolo on a pair's second note: that alone", [lane(), fingered()] == [[0, 0, 0, 2, 4, 0, 4, 0], [3, 4, 6]], (lane(), fingered()))
    pick(5)
    s.lua.execute('MOCK.PV.act("steps", { by = 1 })')
    s.keys(30064)
    now = to_py(s.lua.eval("MOCK.tracks[1].items[1].notes"))
    check("...the second note moved: the tremolo goes to its new pitch",
          first()[5] not in (None, notes[5][2]) and {x[2] for x in now if 3840 <= x[0] < 5760} == {notes[4][2], first()[5]}, now)
    before, n = lane(), s.lua.eval("#MOCK.undo")
    trem(5, 7)
    check("...on the last note, with none after it: nothing done", [lane(), s.lua.eval("#MOCK.undo") - n] == [before, 0], (lane(), s.lua.eval("#MOCK.undo") - n))
    trem(5, 3)
    check("...on a bar's last note: not over the barline", lane() == before, lane())

    # with the mouse, by its strokes: dragged to another note, then clicked and deleted
    def strokes(note):                                      # the middle of a tremolo's strokes, on the screen
        s.idle(3)
        return to_py(s.lua.eval("""(function()
            for _, m in ipairs(require("score_query").marks(MOCK.ST.layout, {})) do
              if m.kind == "artic" and m.name == "tremolo" and m.tick == %d then
                local x, y = require("score_where").screen_of((m.x1 + m.x2) / 2, (m.y1 + m.y2) / 2); return { x, y }
              end
            end end)()""" % (note * 960)))

    s = Session(SETUP)
    s.idle(3)
    s.lua.execute(LENGTH_LUA)
    trem(6, 0)
    fingered()                                              # (the editor's state caught)
    at = strokes(0)
    s.drag(at, (s.heads()[2][0], at[1]))
    check("a fingered tremolo's strokes dragged to another note: from it to the one after", [lane(), fingered()] == [[0, 0, 6, 0, 0, 0, 0, 0], [2]],
          (lane(), fingered()))
    s.click(strokes(2) if fingered() == [2] else at)
    s.keys(6579564)
    check("...clicked and deleted: gone", [lane(), fingered()] == [[0] * 8, []], (lane(), fingered()))
    check("...nothing left of it in the MIDI", not any(s.ccs(k) for k in range(104, 110)), [s.ccs(k) for k in range(104, 110)])


if __name__ == "__main__":
    sys.exit(main())
