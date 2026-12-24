-- @description Score Editor: notation-event probe (ROADMAP 31) - run once in REAPER, read the console
--
-- Answers where the Score Editor's written layer could live:
--   1. Do REAPER notation events (text events of type 15, "NOTE chan pitch ...") stay attached
--      to their note when the note is moved, transposed or resized in the MIDI editor? Tried with
--      an articulation REAPER knows, and with an attribute of our own (does REAPER keep it?).
--   2. Does take data (P_EXT, where the layer is kept now) survive gluing the item? And the
--      notation events?
-- It makes a scratch track with a MIDI item, edits it through the MIDI editor's own actions,
-- reports in the ReaScript console, and deletes the track again. Nothing else is touched.
-- Run it from Actions > Show action list > New action > Load ReaScript... (or the ReaScript editor).

local function log(s) reaper.ShowConsoleMsg(s .. "\n") end

-- a native action by its name in a section (0 = main, 32060 = MIDI editor)
local function action(section_id, name)
  local section = reaper.SectionFromUniqueID(section_id)
  for id = 40000, 42500 do
    if reaper.kbd_getTextFromCmd(id, section) == name then return id end
  end
end

local function notes_and_events(take)
  local _, nn, _, nt = reaper.MIDI_CountEvts(take)
  local notes, evs = {}, {}
  for i = 0, nn - 1 do
    local _, _, _, s, e, chan, pitch = reaper.MIDI_GetNote(take, i)
    notes[#notes + 1] = { s = s, e = e, chan = chan, pitch = pitch }
  end
  for i = 0, nt - 1 do
    local _, _, _, ppq, typ, msg = reaper.MIDI_GetTextSysexEvt(take, i)
    if typ == 15 then evs[#evs + 1] = { ppq = ppq, msg = msg } end
  end
  return notes, evs
end

-- does each note have its notation event, at its start and with its pitch?
local function report(step, take)
  local notes, evs = notes_and_events(take)
  log("  " .. step .. ":")
  for _, n in ipairs(notes) do
    local found
    for _, ev in ipairs(evs) do
      local chan, pitch = ev.msg:match("^NOTE (%d+) (%d+)")
      if math.abs(ev.ppq - n.s) < 0.5 and tonumber(pitch) == n.pitch and tonumber(chan) == n.chan then found = ev end
    end
    log(string.format("    note %d at %d-%d: %s", n.pitch, math.floor(n.s), math.floor(n.e),
                      found and ("event follows: \"" .. found.msg .. "\"") or "NO event attached"))
  end
  for _, ev in ipairs(evs) do log(string.format("    (event at %d: \"%s\")", math.floor(ev.ppq), ev.msg)) end
end

reaper.ClearConsole()
log("Score Editor notation-event probe")
reaper.Undo_BeginBlock()
reaper.PreventUIRefresh(1)
local idx = reaper.CountTracks(0)
reaper.InsertTrackAtIndex(idx, false)
local track = reaper.GetTrack(0, idx)
reaper.GetSetMediaTrackInfo_String(track, "P_NAME", "Score Editor probe (deleted when done)", true)
local start = reaper.GetCursorPosition()
local item = reaper.CreateNewMIDIItemInProj(track, start, start + reaper.TimeMap2_QNToTime(0, 4) - reaper.TimeMap2_QNToTime(0, 0), false)
local take = reaper.GetActiveTake(item)
local q = reaper.MIDI_GetPPQPosFromProjQN(take, reaper.TimeMap2_timeToQN(0, start) + 1) - reaper.MIDI_GetPPQPosFromProjQN(take, reaper.TimeMap2_timeToQN(0, start))
reaper.MIDI_InsertNote(take, false, false, 0, q, 0, 60, 100, true)            -- C4: an articulation REAPER knows
reaper.MIDI_InsertNote(take, false, false, 2 * q, 3 * q, 0, 64, 100, true)    -- E4: an attribute of our own
reaper.MIDI_InsertTextSysexEvt(take, false, false, 0, 15, "NOTE 0 60 articulation staccato", true)
reaper.MIDI_InsertTextSysexEvt(take, false, false, 2 * q, 15, "NOTE 0 64 scoreeditor 960", true)
reaper.MIDI_Sort(take)
reaper.GetSetMediaItemTakeInfo_String(take, "P_EXT:ScoreEditor.probe", "kept", true)
reaper.PreventUIRefresh(-1)
report("as made", take)

-- 1. edits in the MIDI editor
reaper.SelectAllMediaItems(0, false)
reaper.SetMediaItemSelected(item, true)
reaper.Main_OnCommand(40153, 0)                  -- Item: Open in built-in MIDI editor
local editor = reaper.MIDIEditor_GetActive()
if not editor or reaper.MIDIEditor_GetTake(editor) ~= take then
  log("  (could not open the item in the built-in MIDI editor: check Preferences > MIDI editor)")
else
  local steps = {
    "Edit: Select all notes",
    "Edit: Move notes right one grid unit",
    "Edit: Move notes up one semitone",
    "Edit: Lengthen notes one grid unit",
  }
  for _, name in ipairs(steps) do
    local id = action(32060, name)
    if id then
      reaper.MIDIEditor_OnCommand(editor, id)
      if name ~= "Edit: Select all notes" then report("after \"" .. name .. "\"", take) end
    else
      log("  (no MIDI editor action named \"" .. name .. "\" in this REAPER)")
    end
  end
  local close = action(32060, "File: Close window")
  if close then reaper.MIDIEditor_OnCommand(editor, close) end
end

-- 2. glue
-- (by name, else by REAPER's own ids: 41588 "Item: Glue items", 40362 "... ignoring time selection")
local glue = action(0, "Item: Glue items")
for _, id in ipairs({ 41588, 40362 }) do
  if not glue and (reaper.kbd_getTextFromCmd(id, nil) or ""):lower():find("glue") then glue = id end
end
if glue then
  log("  gluing with action " .. glue .. ": \"" .. tostring(reaper.kbd_getTextFromCmd(glue, nil)) .. "\"")
  reaper.SelectAllMediaItems(0, false)
  reaper.SetMediaItemSelected(item, true)
  reaper.Main_OnCommand(glue, 0)
  local glued = reaper.GetTrackMediaItem(track, 0)
  local gtake = glued and reaper.GetActiveTake(glued)
  if gtake then
    local _, kept = reaper.GetSetMediaItemTakeInfo_String(gtake, "P_EXT:ScoreEditor.probe", "", false)
    log("  after gluing: take data (P_EXT) " .. (kept == "kept" and "KEPT" or "LOST"))
    report("after gluing", gtake)
  end
else
  log("  (no action named \"Item: Glue items\")")
end

reaper.DeleteTrack(track)
reaper.Undo_EndBlock("Score Editor notation-event probe", -1)
log("Done (the scratch track is deleted). Copy this console text back to Claude.")
