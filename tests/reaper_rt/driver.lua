-- Real-REAPER check of the Score Editor, run from the test resource folder's __startup.lua by run.ps1
-- (Windows, -Plugins with reaper_score_view.dll) or mac.py (macOS: mac.py driver.lua): a separate -cfgfile
-- config, never the user's. What's asked of the core goes through the tests' modules (tests/score). Writes rt_out/results.txt and
-- rt_out/frame.txt (the editor's window as the view shows it), saves the test project and quits REAPER.
local RES = reaper.GetResourcePath()
local OUT = RES .. "/rt_out/"
local SE = RES .. "/Scripts/ScoreEditor/"
reaper.RecursiveCreateDirectory(OUT, 0)
package.path = debug.getinfo(1, "S").source:match("^@(.*[/\\])") .. "../?.lua;" .. package.path

local log, fails = {}, 0
local function say(s) log[#log + 1] = s end
local function check(label, ok, detail)
  if not ok then fails = fails + 1 end
  say((ok and "PASS " or "FAIL ") .. label .. (detail and ("  (" .. tostring(detail) .. ")") or ""))
end
local function flush(final)
  local f = io.open(OUT .. "results.txt", "w")
  f:write(table.concat(log, "\n"), "\n")
  if final then f:write("FAILS: ", fails, "\n") end
  f:close()
end
local function finish()
  flush(true)
  reaper.Main_SaveProjectEx(0, OUT .. "rt_test.rpp", 8)     -- (8: as the project's own file: clean, quitting doesn't prompt)
  local f = io.open(OUT .. "done.txt", "w"); f:write("done\n"); f:close()
  reaper.Main_OnCommand(40004, 0)                            -- File: Quit REAPER
end

local function ser(t)
  local parts = {}
  for _, v in ipairs(t) do parts[#parts + 1] = type(v) == "table" and ser(v) or tostring(v) end
  return "{" .. table.concat(parts, ",") .. "}"
end

local function notes_of(take)
  local out = {}
  local _, n = reaper.MIDI_CountEvts(take)
  for i = 0, n - 1 do
    local _, sel, _, s, e, _, p = reaper.MIDI_GetNote(take, i)
    out[#out + 1] = { math.floor(s + 0.5), math.floor(e + 0.5), p, sel and 1 or 0 }
  end
  return out
end

local function ccs_of(take, num)
  local out = {}
  local _, _, n = reaper.MIDI_CountEvts(take)
  for i = 0, n - 1 do
    local _, _, _, ppq, msg, _, cc, val = reaper.MIDI_GetCC(take, i)
    if msg == 0xB0 and cc == num then
      local _, shape = reaper.MIDI_GetCCShape(take, i)
      out[#out + 1] = { math.floor(ppq + 0.5), val, shape }
    end
  end
  return out
end

local function vals(list, k) local o = {} for _, v in ipairs(list) do o[#o + 1] = v[k] end return table.concat(o, " ") end

local function add_track(name, notes, ccs, qn_len)
  local idx = reaper.CountTracks(0)
  reaper.InsertTrackAtIndex(idx, true)
  local tr = reaper.GetTrack(0, idx)
  reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", name, true)
  local item = reaper.CreateNewMIDIItemInProj(tr, 0, reaper.TimeMap2_QNToTime(0, qn_len), false)
  local take = reaper.GetActiveTake(item)
  for _, n in ipairs(notes) do
    reaper.MIDI_InsertNote(take, false, false, reaper.MIDI_GetPPQPosFromProjQN(take, n[1]),
                           reaper.MIDI_GetPPQPosFromProjQN(take, n[1] + n[2]), 0, n[3], 90, true)
  end
  for _, c in ipairs(ccs or {}) do
    reaper.MIDI_InsertCC(take, false, false, reaper.MIDI_GetPPQPosFromProjQN(take, c[1]), 0xB0, 0, c[2], c[3])
  end
  reaper.MIDI_Sort(take)
  return tr, item, take
end

------------------------------------------------------------------------- 1. editing via API --
local function editing_checks()
  say("resource path: " .. RES)
  say("REAPER " .. reaper.GetAppVersion())
  local tests = debug.getinfo(1, "S").source:sub(2):match("^.*[/\\]") .. "../"
  local input = dofile(tests .. "score_input.lua")
  local SEL = dofile(tests .. "score_sel.lua")
  local act = dofile(tests .. "score_acts.lua")   -- (the editor's actions: run.ps1 -Plugins with reaper_score_view.dll)
  local notes = {}
  for i, p in ipairs({ 72, 74, 76, 77, 79, 81, 83, 84 }) do notes[#notes + 1] = { i - 1, 1, p } end
  local tr, item, take = add_track("Flute", notes, {}, 8)
  reaper.GetSetMediaTrackInfo_String(tr, "P_EXT:ScoreEditor.midi_profile", "Sample", true)   -- (the markings written as MIDI)
  local takes = SEL.takes({ tr })
  check("its item's take found", #takes == 1, #takes)
  local function ref(i) return { take = take, index = i } end

  SEL.select({ tr }, { ref(0), ref(1) })
  check("notes 1-2 selected", vals(notes_of(take), 4) == "1 1 0 0 0 0 0 0", vals(notes_of(take), 4))
  act({ tr }, "slur")
  local c19 = ccs_of(take, 19)
  check("slur -> CC19 1 at 0, 0 at 1919", ser(c19) == "{{0,1,0},{1919,0,0}}", ser(c19))
  act({ tr }, "dynamic", { name = "f" })
  act({ tr }, "hairpin", { dir = 1 })
  local c11 = ccs_of(take, 11)
  check("f + crescendo -> CC11 96 (linear shape) then ff's 112 but one (no marking shown there)", ser(c11) == "{{0,96,1},{959,113,0}}", ser(c11))
  check("the crescendo is a named undo step", reaper.Undo_CanUndo2(0) == "Score Editor: crescendo", reaper.Undo_CanUndo2(0))

  SEL.select({ tr }, { ref(3) })
  act({ tr }, "state", { name = "staccato", cc = 15, value = 3 })
  local c15 = ccs_of(take, 15)
  check("staccato from note 4 on -> CC15 3 at 2879, kept", ser(c15) == "{{2879,3,0}}", ser(c15))
  act({ tr }, "state", { name = "staccato off", cc = 15, value = 0 })
  c15 = ccs_of(take, 15)
  check("staccato off -> CC15 0 over the note", ser(c15) == "{{2879,0,0}}", ser(c15))

  -- note input: within the item, past its end (extends to the bar end), far past (new 1-bar item)
  input.note(tr, 960 * 5, 960, 84)
  local at5 = notes_of(take)[6]
  check("a letter at QN 5: its note there, over the one there, selected alone", at5[1] == 960 * 5 and at5[3] == 84
        and vals(notes_of(take), 4) == "0 0 0 0 0 1 0 0", ser(at5) .. " " .. vals(notes_of(take), 4))
  local pos = reaper.GetMediaItemInfo_Value(item, "D_POSITION")
  local len = reaper.GetMediaItemInfo_Value(item, "D_LENGTH")
  input.note(tr, 960 * 20, 960, 60)
  len = reaper.GetMediaItemInfo_Value(item, "D_LENGTH")
  local m, ms, me = reaper.TimeMap_QNToMeasures(0, 20)
  say("TimeMap_QNToMeasures(0, 20) -> " .. tostring(m) .. " " .. tostring(ms) .. " " .. tostring(me))
  check("a note 12 QN past the item extends it to the bar end (24 QN = 12 s)", math.abs(len - 12) < 1e-6 and pos == 0, len)
  local ext_notes = notes_of(take)
  check("the extended item holds the note at QN 20", ext_notes[#ext_notes][1] == 960 * 20 and ext_notes[#ext_notes][3] == 60,
        ser(ext_notes[#ext_notes]))
  input.note(tr, 960 * 80, 960, 62)
  local n_items = reaper.CountTrackMediaItems(tr)
  local far = reaper.GetTrackMediaItem(tr, n_items - 1)
  check("a note far past it creates a one-bar item at bar 21 (40 s, 2 s)", n_items == 2 and
        math.abs(reaper.GetMediaItemInfo_Value(far, "D_POSITION") - 40) < 1e-6 and
        math.abs(reaper.GetMediaItemInfo_Value(far, "D_LENGTH") - 2) < 1e-6,
        n_items .. " items, " .. reaper.GetMediaItemInfo_Value(far, "D_POSITION") .. " +" .. reaper.GetMediaItemInfo_Value(far, "D_LENGTH"))
  local far_take = reaper.GetActiveTake(far)
  local fn = notes_of(far_take)
  check("the new item's note is at its start (ppq 0) and selected", #fn == 1 and fn[1][1] == 0 and fn[1][3] == 62 and fn[1][4] == 1, ser(fn))
  reaper.DeleteTrackMediaItem(tr, far)
  takes = SEL.takes({ tr })

  -- delete C6 at QN 7, shorten note 1, then undo the last step
  local idx
  for i, n in ipairs(notes_of(take)) do if n[1] == 6720 and n[3] == 84 then idx = i - 1 end end
  SEL.select({ tr }, { ref(idx) })
  local before_n = #notes_of(take)
  act({ tr }, "delete_notes")
  check("delete removes the selected note", #notes_of(take) == before_n - 1, #notes_of(take))
  input.rest(tr, 480, 480)
  local first = notes_of(take)[1]
  check("a rest in C5's second half: an eighth", first[3] == 72 and first[2] == 480, ser(first))
  say("Undo_CanUndo2 -> " .. tostring(reaper.Undo_CanUndo2(0)))
  reaper.Main_OnCommand(40029, 0)
  first = notes_of(take)[1]
  check("Ctrl+Z (40029) restores the quarter note (slurred: 20 ms over the next)", first[2] == 998 and first[3] == 72, ser(first))
  reaper.Main_OnCommand(40030, 0)
  first = notes_of(take)[1]
  check("Ctrl+Y (40030) redoes it", first[2] == 480, ser(first))

  -- the core on real project data (its model and layout: tests/score/core.lua)
  local C, Q = require("score.core"), dofile(tests .. "score_query.lua")
  reaper.SetOnlyTrackSelected(tr)
  local lay = Q.lay()                              -- (read and laid out as the editor's frame does: frame.rs)
  local hits, marks = lay and Q.notes(lay, {}) or {}, lay and Q.marks(lay, {}) or {}
  check("the core's reading and layout of the real project", #lay.staves == 1 and Q.obj_of(lay.staves[1].track) == tr and #hits >= 8,
        #lay.staves .. " staves, " .. #hits .. " hits, " .. #marks .. " markings")
  local kinds = {}
  for _, m in ipairs(marks) do kinds[m.kind] = (kinds[m.kind] or 0) + 1 end
  check("the core sees the slur/legato, the f and the hairpin",
        (kinds.slur or 0) + (kinds.legato or 0) + (kinds.text or 0) >= 1 and (kinds.dyn or 0) >= 1 and (kinds.pin or 0) >= 1,
        string.format("slurs %d legato %d texts %d dyn %d hairpins %d", kinds.slur or 0, kinds.legato or 0, kinds.text or 0,
                      kinds.dyn or 0, kinds.pin or 0))

  -- a stem turned over, laid out again within the edit, then its end dragged (the eighth's at QN 0)
  local ED = require("score.editor")
  dofile(tests .. "press.lua")(ED)                 -- (the mouse's press, a step at a time)
  local function flag()                            -- (its end's height past its notehead, up > 0; its place among the markings)
    local l = Q.lay()
    local m = Q.marks(l, { kinds = { flag = true } })[1]
    local h = m and Q.notes(l, { ids = true, tick = m.tick })[1]
    return m and h and (h.y1 + h.y2) / 2 - m.anchors[2], m and m.i
  end
  local function kept() return select(2, reaper.GetSetMediaTrackInfo_String(tr, "P_EXT:ScoreEditor.marks_dy", "", false)) end
  SEL.select({ tr }, { ref(0) })
  local was = flag()
  ED.act({ act = "flip_stems", shown = true })     -- (on the score just laid out)
  local now, i = flag()
  check("X on the eighth: its stem as long on the other side, one named step", was and now and math.abs(was + now) < 1e-4 and math.abs(was) > 1
        and reaper.Undo_CanUndo2(0) == "Score Editor: flip stems", tostring(was) .. " -> " .. tostring(now) .. ", " .. tostring(reaper.Undo_CanUndo2(0)))
  local before = kept()
  ED.press({ op = "press", facts = { kind = "mark", x = 100, y = 100, cap = 1 } })
  ED.press({ op = "set", mark = i })
  ED.press({ op = "lift", layout = true })
  local sp = 9                                     -- (the editor's zoom as it starts)
  local a = ED.press({ op = "drag", mx = 100, my = 100 + 1.5 * sp, cap = 1, ui = 1, sp = sp, layout = true })
  ED.press({ op = "crossed", my = 100 + 1.5 * sp, layout = true })
  ED.press({ op = "release", layout = true })
  ED.press({ op = "end" })
  local longer = flag()
  check("its end dragged down a space and a half, let go: kept with the track, one named step", a.edited and math.abs(now - longer - 1.5) < 0.13
        and kept() ~= before and reaper.Undo_CanUndo2(0) == "Score Editor: move stem", tostring(longer) .. ", " .. kept() .. ", " .. tostring(reaper.Undo_CanUndo2(0)))
  reaper.Main_OnCommand(40029, 0)
  check("Ctrl+Z: as it was", kept() == before, kept())

  -- copied, pasted over a note, then past the item's end (the caret there), repeated, cut; undone
  local function undone() return tostring(reaper.Undo_CanUndo2(0)) end
  local function at(q)                             -- (the notes starting at a QN: pitches)
    local o = {}
    for i = 0, reaper.CountTrackMediaItems(tr) - 1 do
      local t = reaper.GetActiveTake(reaper.GetTrackMediaItem(tr, i))
      for _, n in ipairs(notes_of(t)) do if math.abs(reaper.MIDI_GetProjQNFromPPQPos(t, n[1]) - q) < 0.003 then o[#o + 1] = n[3] end end
    end
    return table.concat(o, " ")
  end
  local function run(name) flag(); return ED.act({ act = name, shown = true }) end      -- (on the score as it is now)
  local function start(q) for i, n in ipairs(notes_of(take)) do if math.abs(n[1] - q * 960) < 3 then return i - 1 end end end
  SEL.select({ tr }, { ref(start(2)), ref(start(3)) })
  local was2, was3 = at(2), at(3)
  local r = run("copy")
  check("two notes copied: nothing edited", not r.edited and undone() == "Score Editor: flip stems", undone())
  SEL.select({ tr }, { ref(start(20)) })
  r = run("paste")
  check("pasted over the note at QN 20: both there, selected, one named step", r.edited and at(20) == was2 and at(21) == was3
        and reaper.MIDI_EnumSelNotes(take, -1) >= 0 and undone() == "Score Editor: paste", at(20) .. " " .. at(21) .. ", " .. undone())
  reaper.Main_OnCommand(40029, 0)
  check("Ctrl+Z: the note there back", at(20) == "60" and at(21) == "", at(20) .. " " .. at(21))
  SEL.select({ tr }, {})
  for k, v in pairs({ input = true, caret = 960 * 28, caret_staff = 1 }) do
    reaper.ScoreCore_EditorSet(k, v == true and 1 or v, v == true and 2 or 1, ED.id())
  end
  local items, length = reaper.CountTrackMediaItems(tr), reaper.GetMediaItemInfo_Value(item, "D_LENGTH")
  r = run("paste")
  check("at the caret past the item's end: an item there for them", r.edited and at(28) == was2 and at(29) == was3
        and (reaper.CountTrackMediaItems(tr) > items or reaper.GetMediaItemInfo_Value(item, "D_LENGTH") > length),
        at(28) .. " " .. at(29) .. ", " .. reaper.CountTrackMediaItems(tr) .. " items, " .. reaper.GetMediaItemInfo_Value(item, "D_LENGTH") .. " s")
  r = run("repeat")
  check("repeated: again right after them", at(30) == was2 and at(31) == was3 and undone() == "Score Editor: paste", at(30) .. " " .. at(31) .. ", " .. undone())
  r = run("cut")
  check("cut: gone, one named step", at(30) == "" and at(31) == "" and at(28) == was2 and undone() == "Score Editor: delete notes", at(30) .. ", " .. undone())
  for _ = 1, 3 do reaper.Main_OnCommand(40029, 0) end
  check("Ctrl+Z three times: as it was", at(28) == "" and reaper.CountTrackMediaItems(tr) == items
        and math.abs(reaper.GetMediaItemInfo_Value(item, "D_LENGTH") - length) < 1e-9, at(28) .. ", " .. reaper.CountTrackMediaItems(tr) .. " items")
  reaper.ScoreCore_EditorSet("input", 0, 2, ED.id())
  takes = SEL.takes({ tr })
  SEL.select({ tr }, {})

  -- the MIDI changed by hand pushed back, pulled; a bar put in; the profile taken off and put back; a
  -- keyboard's track split (take_acts.rs); each undone
  local function plays() local o = {}; for i, n in ipairs(notes_of(take)) do o[i] = string.format("%d-%d %d v%d", n[1], n[2], n[3], select(8, reaper.MIDI_GetNote(take, i - 1))) end return table.concat(o, ", ") end
  local function acted(name, facts) flag(); local op = { act = name, shown = true }; for k, v in pairs(facts or {}) do op[k] = v end return ED.act(op) end
  local first = start(4)
  local as_written = plays()
  local _, _, _, s, e = reaper.MIDI_GetNote(take, first)
  reaper.MIDI_SetNote(take, first, nil, nil, s, e - 200, nil, nil, 33, true)
  reaper.MIDI_Sort(take)
  reaper.Undo_OnStateChangeEx("by hand", 4, -1)                    -- (as REAPER's MIDI editor does: Ctrl+Z goes back to it)
  local by_hand = plays()
  SEL.select({ tr }, { ref(first) })
  local link = select(2, reaper.GetProjExtState(0, "ScoreEditor", "link"))
  acted("push", { say = true })
  local said = tostring(reaper.ScoreCore_EditorState()):match("Push to MIDI: [^\"]*") or ""
  check("a note changed by hand in the MIDI, pushed: as written again, said, one named step", by_hand ~= as_written and plays() == as_written
        and undone() == "Score Editor: push to MIDI" and said:find("played as written again", 1, true), plays() .. " | " .. said .. " | link " .. link)
  reaper.Main_OnCommand(40029, 0)
  check("Ctrl+Z: as changed by hand", plays() == by_hand, plays())
  acted("pull", { tracks = { reaper.GetMediaTrackInfo_Value(tr, "IP_TRACKNUMBER") - 1 } })
  check("...pulled: the MIDI as it is, one named step", plays() == by_hand and undone() == "Score Editor: pull from MIDI", plays() .. " " .. undone())
  acted("push", { tracks = { reaper.GetMediaTrackInfo_Value(tr, "IP_TRACKNUMBER") - 1 } })
  check("...then pushed: it's what the score has now", plays() == by_hand, plays())
  reaper.Main_OnCommand(40029, 0); reaper.Main_OnCommand(40029, 0)
  local at20, before_bar = at(20), reaper.GetMediaItemInfo_Value(item, "D_LENGTH")
  SEL.select({ tr }, {})
  reaper.SetEditCurPos(reaper.TimeMap2_QNToTime(0, 5), false, false)
  acted("insert_bar")
  check("a bar put in after the edit cursor's: the note at QN 20 at 24, one named step", at20 ~= "" and at(24) == at20 and undone() == "Score Editor: insert bar",
        at20 .. " | " .. at(24) .. " | " .. undone())
  reaper.Main_OnCommand(40029, 0)
  takes = SEL.takes({ tr })
  check("Ctrl+Z: the bar gone", at(20) == at20 and math.abs(reaper.GetMediaItemInfo_Value(item, "D_LENGTH") - before_bar) < 1e-6, at(20))
  local place = math.floor(reaper.GetMediaTrackInfo_Value(tr, "IP_TRACKNUMBER") + 0.5) - 1
  local c15 = ser(ccs_of(take, 19))
  reaper.GetSetMediaTrackInfo_String(tr, "P_EXT:ScoreEditor.midi_profile", "", true)
  acted("profile_changed", { tracks = { place } })
  local none19 = ser(ccs_of(take, 19))
  reaper.GetSetMediaTrackInfo_String(tr, "P_EXT:ScoreEditor.midi_profile", "Sample", true)
  acted("profile_changed", { tracks = { place } })
  check("its MIDI profile taken off: the slur's CC out of the MIDI; back on: there again", c15 ~= "{}" and none19 == "{}" and ser(ccs_of(take, 19)) == c15
        and undone() == "Score Editor: MIDI profile", c15 .. " | " .. none19 .. " | " .. ser(ccs_of(take, 19)) .. " | " .. undone())
  local keys, kitem, ktake = add_track("Keys", { { 0, 1, 72 }, { 0, 1, 48 }, { 1, 1, 50 }, { 1, 2, 76 } }, {}, 4)
  reaper.Undo_OnStateChangeEx("a track", -1, -1)
  local kplace, count = math.floor(reaper.GetMediaTrackInfo_Value(keys, "IP_TRACKNUMBER") + 0.5) - 1, reaper.CountTracks(0)
  flag()
  ED.act({ act = "split_hands", shown = true, track = kplace })
  local names = {}
  for i = kplace, reaper.CountTracks(0) - 1 do names[#names + 1] = select(2, reaper.GetSetMediaTrackInfo_String(reaper.GetTrack(0, i), "P_NAME", "", false)) end
  local function hand(i) local t = reaper.GetTrack(0, kplace + i); local k = t and reaper.GetTrackMediaItem(t, 0); return k and vals(notes_of(reaper.GetActiveTake(k)), 3) or "" end
  check("a keyboard's track split: a folder, its hands' tracks with their notes, one named step", table.concat(names, "/") == "Keys/R.H./L.H."
        and hand(1) == "72 76" and hand(2) == "48 50" and undone() == "Score Editor: split into R.H. and L.H.", table.concat(names, "/") .. " | " .. hand(1) .. " | " .. hand(2) .. " | " .. undone())
  reaper.Main_OnCommand(40029, 0)
  check("Ctrl+Z: one track again, its four notes", reaper.CountTracks(0) == count and (hand(0) == "72 48 50 76" or hand(0) == "48 72 50 76"), reaper.CountTracks(0) .. " tracks, " .. hand(0))
  reaper.DeleteTrack(reaper.GetTrack(0, kplace))
  takes = SEL.takes({ tr })
  SEL.select({ tr }, {})

  -- lyrics typed under a note and the next (lyrics.rs), removed; the staff dragged down (lifts.rs)
  local function lyrics() return select(2, reaper.GetSetMediaTrackInfo_String(tr, "P_EXT:ScoreEditor.lyrics", "", false)) end
  local function picked() local i = reaper.MIDI_EnumSelNotes(take, -1); return i >= 0 and reaper.MIDI_EnumSelNotes(take, i) < 0 and i or nil end
  local q1 = start(2)
  SEL.select({ tr }, { ref(q1) })
  acted("lyric_start")
  local mine = {}
  for i, c in ipairs({ 108, 233, 45, 108, 111, 8, 97, 27 }) do     -- (l, e acute, -, l, o, Backspace, a, Esc)
    mine[i] = tostring(acted("lyric_key", { c = c, ctrl = false }).mine)
  end
  check("lyrics typed under a note and the next: kept with the track as typed, the next note selected, the step named",
        lyrics() == "2\t-\tl\195\169\n3\t\tla\n" and picked() == start(3) and table.concat(mine, " ") == ("true "):rep(7) .. "true"
        and undone() == "Score Editor: lyrics", lyrics():gsub("%c", " ") .. " | " .. tostring(picked()) .. " | " .. table.concat(mine, " ") .. " | " .. undone())
  check("...a key once it's done isn't theirs", acted("lyric_key", { c = 97, ctrl = false }).mine == false and lyrics():sub(-3) == "la\n")
  SEL.select({ tr }, { ref(start(2)), ref(start(3)) })
  acted("lyric_remove")
  check("...removed from both notes, one named step", lyrics() == "" and undone() == "Score Editor: remove lyrics", lyrics() .. " | " .. undone())
  reaper.Main_OnCommand(40029, 0)
  check("Ctrl+Z: the lyrics back", lyrics() == "2\t-\tl\195\169\n3\t\tla\n", lyrics():gsub("%c", " "))
  reaper.ScoreCore_Undo("start", "", 0)                    -- (as the editor does when it opens: the layout copied on the master track)
  local function room() return select(2, reaper.GetProjExtState(0, "ScoreEditor", "line_gaps")) end
  flag()
  ED.press({ op = "press", facts = { kind = "band", x = 100, y = 100, cap = 1, gap = { 1, 0 } } })
  local gone = {}
  for i, y in ipairs({ 110, 110 + 9, 100 + 2.5 * 9, 100 + 2.5 * 9 }) do
    gone[i] = tostring(ED.press({ op = "drag", mx = 100, my = y, cap = 1, ui = 1, sp = sp, layout = true }).edited)
    flag()
  end
  ED.press({ op = "release", layout = true })
  ED.press({ op = "end" })
  check("a selected staff dragged down two spaces and a half: that room over its line kept with the project, one named step",
        room() == "0:line=2.5;" and table.concat(gone, " ") == "false true true false" and undone() == "Score Editor: space between staves",
        room() .. " | " .. table.concat(gone, " ") .. " | " .. undone())
  reaper.Main_OnCommand(40029, 0)
  reaper.ScoreCore_Undo("poll", "", 0)                     -- (as the editor does each frame: the master track's copy read back)
  check("Ctrl+Z: as it was", room() == "", room())

  -- what a click, a box and the keys select, and the edit cursor they move (select_acts.rs)
  SEL.select({ tr }, {})
  flag()
  local function chosen()                          -- (the MIDI's notes selected, by where they start; how many the score shows so)
    local o, shown = {}, 0
    for _, n in ipairs(SEL.selected({ tr })) do o[#o + 1] = string.format("%.4g", reaper.MIDI_GetProjQNFromPPQPos(n.take, (select(4, reaper.MIDI_GetNote(n.take, n.index))))) end
    local all = reaper.ScoreCore_FindNotes('{"starts":true,"ids":true}')
    for _, h in ipairs(dofile(tests .. "score_query.lua").hits(load(all)())) do if h.note.sel then shown = shown + 1 end end
    return table.concat(o, " ") .. " shown " .. shown
  end
  local function head(q) return Q.notes(Q.lay(), { ids = true, starts = true, tick = q * 960 })[1] end
  local function cursor() return reaper.TimeMap2_timeToQN(0, reaper.GetCursorPosition()) end
  local function press(k, facts)
    ED.press({ op = "press", facts = { kind = "note", x = 100, y = 100, cap = 1 } })
    facts.act, facts.shown = k, true
    local r = ED.act(facts)
    ED.press({ op = "end" })
    return r
  end
  local undo_was = undone()
  local one, two = head(2), head(3)
  local r1 = press("click_note", { i = one.i, how = "only", anchor = true, piece = true })
  local c1 = chosen()
  press("click_note", { i = two.i, how = "add" })
  check("a note clicked: it alone selected, in the MIDI and on the score; Shift: the next with it", r1.reselected and c1 == "2 shown 1" and chosen() == "2 3 shown 2", c1 .. " | " .. chosen())
  reaper.SetEditCurPos(0, false, false)
  local ry = ED.act({ act = "cursor_to_selection", shown = true })
  check("Y: the edit cursor at the first note selected", math.abs(cursor() - 2) < 1e-6 and ry.to == 1920, cursor())
  local rm = ED.act({ act = "move_selection", shown = true, dir = 1 })
  local moved = chosen()
  ED.act({ act = "deselect", shown = true })
  check("Right: the note after them; Esc: none", moved:match(" shown 1$") and rm.to and rm.to > 2880 and chosen() == " shown 0", moved .. " | " .. chosen())
  ED.act({ act = "select_staves", shown = true })
  local every = #SEL.selected({ tr })
  check("Ctrl+A: every bar, every note", every == #notes_of(take) and ED.bars({ op = "range" }).range ~= nil, every .. " of " .. #notes_of(take))
  ED.press({ op = "press", facts = { kind = "band", x = 100, y = 100, cap = 1 } })
  local s1 = require("score.port").chunk(reaper.ScoreCore_Layout(), "layout").staves[1]
  local rb = ED.press({ op = "release", layout = true, mx = 100, my = 100, x = two.x1 + 2, y = s1.top + 1, staff = 1 })
  ED.press({ op = "end" })
  check("a click between two notes of a bar: that bar selected, the edit cursor there", rb.reselected and chosen():match("^0 ") == "0 " and cursor() > 3 and cursor() < 4, chosen() .. " | " .. cursor())
  check("...no undo step of any of it", undone() == undo_was, undone())

  -- what the markings' menus, the dictionary and the settings' dialogs do (menu_acts.rs)
  SEL.select({ tr }, { ref(start(2)), ref(start(3)) })
  acted("hairpin", { dir = 1 })
  SEL.select({ tr }, {})
  flag()
  local function hairpin()
    local seen = {}
    for _, m in ipairs(Q.marks(Q.lay(), {})) do
      if m.kind == "pin" and math.abs(m.tick - 1920) < 2 then return m.i end
      if m.kind == "pin" then seen[#seen + 1] = m.tick end
    end
    return nil, table.concat(seen, " ")
  end
  local function pins() return select(2, reaper.GetSetMediaTrackInfo_String(tr, "P_EXT:ScoreEditor.pins_text", "", false)) end
  local function kept(k) return select(2, reaper.GetProjExtState(0, "ScoreEditor", k)) end
  local i, others = hairpin()
  local menu = i and acted("mark_menu", { i = i }).pick or {}
  local rt = i and acted("mark_menu", { i = i, picked = 3 }) or {}
  check("a hairpin's menu; written as text: kept with its track, one named step", menu.menu == "Hide\tCtrl+Shift+H|Delete\tDelete|Write as text (cresc.)"
        and rt.edited and math.abs((tonumber(pins()) or 0) - 2) < 0.002 and undone() == "Score Editor: hairpin as text", tostring(menu.menu) .. " (others at " .. tostring(others) .. ") | " .. pins() .. " | " .. undone())
  reaper.Main_OnCommand(40029, 0)
  check("Ctrl+Z: a wedge again", pins() == "", pins())
  local rd = acted("add_marking", { typed = { " sul G | \195\169 " } })
  local r2 = rd.pick and acted("add_marking", { typed = rd.pick.facts.typed, picked = 1 }) or {}
  local again = acted("add_marking", { typed = { "sul G | \195\169" } }).problem
  check("a marking added to the dictionary: kept with the project, which is marked as changed; twice: said",
        kept("custom_markings") == "sul G %7C %C3%A9|none" and r2.pick == nil and again == "That marking is already in the dictionary." and reaper.IsProjectDirty(0) == 1,
        kept("custom_markings") .. " | " .. tostring(again) .. " | " .. reaper.IsProjectDirty(0))
  -- (what an action asks first, open in the view: asks.rs)
  local function now_shown() reaper.ScoreCore_EditorVersion(ED.id()) return load(reaper.ScoreCore_EditorState())() end
  local now = acted("page_setup").asked and now_shown().dialog
  ED.dialog({ op = "close" })
  local bad = acted("page_setup", { typed = { "2", "0", "3" } }).problem
  acted("page_setup", { typed = { "6.5", "1.25", "4" } })
  check("the page's settings typed: the project's and the user's; out of bounds: said",
        (bad or ""):match("^Enter staff size") and kept("staff_mm") == "6.5" and kept("default_staff_gap") == "1.25" and reaper.GetExtState("ScoreEditor", "default_group_gap") == "4",
        tostring(bad) .. " | " .. kept("staff_mm") .. " " .. kept("default_staff_gap") .. " " .. kept("default_group_gap"))
  acted("page_setup", { typed = { now.fields[1].text, now.fields[2].text, now.fields[3].text } })
  local at = math.floor(reaper.GetMediaTrackInfo_Value(tr, "IP_TRACKNUMBER")) - 1
  local function of(key) return select(2, reaper.GetSetMediaTrackInfo_String(tr, "P_EXT:ScoreEditor." .. key, "", false)) end
  local function trans() return of("transposition") end
  local rn = acted("transposition", { name = "Flute", tracks = { at }, typed = { "2.5" } }).problem
  acted("transposition", { name = "Flute", tracks = { at }, typed = { "-3" } })
  local low = trans()
  acted("transposition", { name = "Flute", tracks = { at }, typed = { "" } })
  check("a transposition typed: kept with its track, spelled; nothing typed: its name's again; no whole number: said",
        rn and low == "-3:-2" and trans() == "", tostring(rn) .. " | " .. low .. " | " .. trans())
  flag()                                           -- (then no score laid out again: its only staff hidden)
  ED.act({ act = "staff_data", shown = true, writes = { { at, "hidden", "1" } } })
  local hidden = of("hidden") == "1"
  ED.act({ act = "staff_data", shown = true, writes = { { at, "hidden", "" } } })
  check("a staff hidden from its menu, then shown again", hidden and of("hidden") == "",
        tostring(hidden) .. " " .. of("hidden"))

  -- Instrument Setup and MIDI Setup over it (setup_acts.rs): drawn, a cell pressed, what it asks typed;
  -- a MIDI profile made, a rule set in it, the profile deleted once that's confirmed
  local function setup(op) op.shown = true; return ED.setup(op) end
  local function drawn()                                           -- (each table's title: the large text; how much is drawn)
    local r = load(assert(reaper.ScoreCore_Overlays(require("score.wire").json({ id = ED.id(), native = true, mx = -1, my = -1,
      view = { layout = true, w = 900, h = 700, gutter = 0, toolbar = 0, ui = 1 } })), reaper.ScoreCore_Error()))()
    local titles, n = {}, 0
    for l in r.text:match("W\n(.*)$"):gmatch("[^\n]+") do
      local hex = l:match("^T Arial 17%S* 1 .* (%x+)$")
      local t = hex and hex:gsub("%x%x", function(c) return string.char(tonumber(c, 16)) end)
      if t == "Instrument Setup" or (t or ""):find("^MIDI Setup") then titles[#titles + 1] = t end
      n = n + 1
    end
    return titles, n
  end
  local before = select(2, drawn())
  setup({ op = "open" })
  local tables, shapes = drawn()
  local row
  local name = select(2, reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", "", false))
  local asked
  for i = 1, reaper.CountTracks(0) do                              -- (its row: the one whose name is offered)
    asked = acted("setup_cell", { row = i, col = "name" }).asked and now_shown().dialog
    if asked and asked.fields[1].text == name then row = i break end
  end
  local offered = asked.fields[1].text
  -- (its OK, the name typed in it)
  local function typed(v) ED.dialog({ op = "fill", values = { (v:gsub(".", function(c) return ("%02x"):format(c:byte()) end)) } }) return ED.dialog({ op = "key", c = 13, cap = 0 }) end
  local done = typed("Oboe d'amore").done
  local named = select(2, reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", "", false))
  acted("setup_cell", { row = row, col = "name" })
  typed(name)
  check("Instrument Setup drawn; an instrument's name pressed, typed: its track's", #tables == 1 and shapes > before + 10 and offered == name and named == "Oboe d'amore" and done.edited and done.did == "setup_name" and not now_shown().dialog
        and select(2, reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", "", false)) == name, #tables .. " | " .. tostring(offered) .. " | " .. named)
  local was_profile = of("midi_profile")
  acted("setup_cell", { row = row, col = "midi" })
  local both = #drawn()
  acted("midi_new", { typed = { "RT Mine" } })
  local file = RES .. "/ScoreEditor/MIDI Profiles/RT Mine.json"
  local function text() local f = io.open(file, "r"); if not f then return "" end; local t = f:read("a"); f:close(); return t end
  local made, on = text(), of("midi_profile")
  local wrong = acted("midi_rule", { mark = "slur", t = "keyswitch", typed = { "X9", "100", "1" } }).problem
  acted("midi_rule", { mark = "slur", t = "keyswitch", typed = { "C1", "100", "1" } })
  local set = text():match('"slur": (%b{})') or ""
  local low = 0
  for _, k in ipairs(notes_of(take)) do if k[3] == 24 then low = low + 1 end end
  check("MIDI Setup over it: a profile made (its file, the instrument's), a rule typed wrong said, right set in the file and played (the slur's keyswitch)",
        both == 2 and made:find('"RT Mine"', 1, true) and on == "RT Mine" and wrong and set:find('"note": 24') and low > 0 and undone() == "Score Editor: MIDI profile",
        both .. " | " .. on .. " | " .. tostring(wrong) .. " | " .. set .. " | " .. low .. " | " .. undone())
  acted("midi_delete")
  local q = now_shown().said
  local kept_file = text() ~= ""
  ED.say({ op = "answer", yes = true })
  local after = 0
  for _, k in ipairs(notes_of(take)) do if k[3] == 24 then after = after + 1 end end
  check("...deleted: asked first; then its file gone, the instrument on none, its keyswitches out of the MIDI", q.text:find("1 instrument in this project uses it", 1, true) and kept_file
        and text() == "" and of("midi_profile") == "" and after == 0, q.text .. " | " .. of("midi_profile") .. " | " .. after)
  acted("midi_profile", { picked = 2 })                           -- (none, then the editor's own: Sample)
  check("...the editor's own profile picked: the instrument's", of("midi_profile") == "Sample", of("midi_profile"))
  if was_profile ~= "Sample" then acted("midi_profile", { picked = 1 }) end
  local e1, e2 = setup({ op = "key", c = 27 }), setup({ op = "key", c = 27 })
  check("...Esc, Esc: MIDI Setup closed, then Instrument Setup", e1.act == "closed" and e1.which == "midi" and e2.act == "closed" and e2.which == "setup",
        tostring(e1.which) .. " " .. tostring(e2.which))
  SEL.select({ tr }, {})
  return tr
end

---------------------------------------------------------------------- 2. the window itself --
-- (the view's dump: what it shows; examples/render makes it a picture)
local function capture(path)
  if not reaper.ScoreView_Dump then say("(no ScoreView_Dump here: macOS's window is looked at by mac.lua)") return end
  check("the window's drawing written out", reaper.ScoreView_Dump(path) == true)
  local f = io.open(path, "r")
  local text = f and f:read("a") or ""
  if f then f:close() end
  local w, h = text:match("\n@window %-?%d+ %-?%d+ (%d+) (%d+)")
  local said = {}
  for hex in (text:match("\n@overlay\n(.-)\n@view") or ""):gmatch("\nT Arial [^\n]- (%x+)%f[\n\0]") do
    said[(hex:gsub("%x%x", function(c) return string.char(tonumber(c, 16)) end))] = true
  end
  return tonumber(w), tonumber(h), said, text
end

local function render_checks(flute)
  -- a second staff with techniques, vibrato, dynamics and beamed 8ths
  local cello_notes = { { 0, 1, 48 }, { 1, 1, 50 }, { 2, 0.5, 52 }, { 2.5, 0.5, 53 }, { 3, 1, 55 },
                        { 4, 1.5, 43 }, { 5.5, 0.5, 45 }, { 6, 2, 47 } }
  local cello = add_track("Cellos", cello_notes, { { 0, 11, 64 }, { 4 - 1 / 960, 18, 12 }, { 4, 11, 96 },
                                                   { 6 - 1 / 960, 18, 0 }, { 6 - 1 / 960, 20, 6 } }, 8)
  reaper.SetOnlyTrackSelected(flute)
  reaper.SetTrackSelected(cello, true)
  reaper.SetExtState("ScoreEditor", "window", "0 40 40 1100 420", false)
  reaper.SetExtState("ScoreEditor", "space", "10", false)
  reaper.UpdateArrange()
  dofile(SE .. "Score Editor.lua")
  local t0 = reaper.time_precise()
  local shots = 0
  local function wait()
    local ok, err = pcall(function()
      local t = reaper.time_precise() - t0
      if shots == 0 and t > 2.0 then
        local w, h, said, text = capture(OUT .. "frame.txt")
        shots = 1
        local own = reaper.ScoreView_Window('{"op":"state"}')
        check("the editor's window open", own:find('"open":true', 1, true) ~= nil, own)
        check("the two staves laid out", #require("score.port").chunk(reaper.ScoreCore_Layout(), "layout").staves == 2)
        if not w then flush() reaper.defer(wait) return end
        say(string.format("window %sx%s captured", w, h))
        check("the view covers the editor's window", own:find('"w":' .. w .. ",", 1, true) and own:find('"h":' .. h .. ",", 1, true), own)
        check("the toolbar, the palette and the zoom drawn in it", said.View and said.Score and said.Layout and said.V1 and said["Zoom: 10.00"]
              and select(2, text:gsub("\nE Leland ", "")) >= 20)
        check("the staves' names drawn, in the pages", text:find("\nT ", 1, true) ~= nil and text:find("\n@line ", 1, true) ~= nil)
        flush()
      elseif shots == 1 and t > 3.0 then
        finish()
        return
      end
      reaper.defer(wait)
    end)
    if not ok then say("ERROR in render step: " .. tostring(err)); finish() end
  end
  reaper.defer(wait)
end

local ok, err = xpcall(function()
  local flute = editing_checks()
  flush()
  render_checks(flute)
end, debug.traceback)
if not ok then
  say("ERROR: " .. tostring(err))
  finish()
end
