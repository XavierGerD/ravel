-- Repairs the MIDI items hurt by the start-offset bug fixed on 2026-12-01 (score/edit.lua,
-- set_item_end). REAPER's MIDI_SetItemExtents, given the start of an item on a tempo change (a hair
-- under a beat in the time map), began the item's MIDI a tick before the item: the notes it had
-- then went a tick early, and those on its first tick before the item, silent and out of the score
-- (a bar repeated or pasted after it, or a note written there, seemed to empty it). Notes copied
-- from such an item were pasted a tick early too.
--
-- Of each MIDI item whose notes are all on the grid (a multiple of 8 ticks: every usual rhythm
-- down to 32nd triplets) or a tick before it:
--   * the notes a tick early go onto the grid. The item is pasted over itself as the Score Editor
--     pastes a bar (score_core's copy_acts.rs: its act onto_grid), so what it keeps about them (written lengths, articulations,
--     ornaments, markings) goes along, and the lanes stay where they are;
--   * the notes just before its start (2 ticks at most: silent, not in the score) are deleted.
-- An item with notes elsewhere off the grid (played in, irregular tuplets) is left as it is and
-- named. The takes keep their start offsets: the editor reads through them, and since the fix
-- one made longer no longer moves its MIDI.
--
-- It says what it would change and asks first; one undo step. Run it in REAPER, the project open
-- (best with the Score Editor closed): Actions > Show action list > New action > Load ReaScript...

local TITLE = "Score Editor: repair notes a tick off the beat"

local function exists(p) local f = io.open(p, "r"); if f then f:close(); return true end return false end
-- the Score Editor's modules: the installed ones (they go with the installed extension), else this
-- repository's, among its tests
if not package.loaded["score.core"] then
  local _, path = reaper.get_action_context()
  local repo = ((path or ""):match("^(.*[\\/])") or "") .. "../tests/"
  local installed = reaper.GetResourcePath() .. "/Scripts/ScoreEditor/"
  package.path = (exists(installed .. "score/core.lua") and installed or repo) .. "?.lua;" .. package.path
end
local W = require("score.wire")
local HERE = (package.searchpath("score.wire", package.path) or ""):gsub("score[\\/]wire%.lua$", "")
local TPQ = 960
local GRID = 8                                 -- (copy_acts.rs's)
local ID = 4244                                -- (the core's for it, no window's)

local function span(item)
  local pos = reaper.GetMediaItemInfo_Value(item, "D_POSITION")
  return reaper.TimeMap2_timeToQN(0, pos), reaper.TimeMap2_timeToQN(0, pos + reaper.GetMediaItemInfo_Value(item, "D_LENGTH"))
end

-- the score's notes of a track, by take, as the core reads them (written start n.s in ticks, n.id
-- its MIDI note)
local function score_notes(track)
  local by = {}
  for _, n in ipairs(require("score.port").chunk(reaper.ScoreCore_SourceNotes(track), "ScoreCore_SourceNotes")) do
    local take = reaper.GetActiveTake(reaper.GetTrackMediaItem(track, n.item))
    n.id = { take = take, index = n.index }
    by[take] = by[take] or {}
    table.insert(by[take], n)
  end
  return by
end

-- the take's notes starting just before its item (2 ticks at most): { take, index }
local function hidden_notes(take, qs)
  local out = {}
  local _, count = reaper.MIDI_CountEvts(take)
  for k = 0, count - 1 do
    local _, _, _, s = reaper.MIDI_GetNote(take, k)
    local q = reaper.MIDI_GetProjQNFromPPQPos(take, s)
    if q < qs - 1e-9 and q > qs - 2.5 / TPQ then out[#out + 1] = { take = take, index = k } end
  end
  return out
end

-- what to repair: { track, name, item, take, early = notes a tick early, hidden = count, odd = notes
-- elsewhere off the grid (then nothing moved) }
local function plan()
  local out = {}
  for t = 0, reaper.CountTracks(0) - 1 do
    local track = reaper.GetTrack(0, t)
    local _, name = reaper.GetTrackName(track)
    local by = score_notes(track)
    for i = 0, reaper.CountTrackMediaItems(track) - 1 do
      local item = reaper.GetTrackMediaItem(track, i)
      local take = reaper.GetActiveTake(item)
      if take and reaper.TakeIsMIDI(take) then
        local qs = span(item)
        local early, odd = 0, 0
        for _, n in ipairs(by[take] or {}) do
          local r = n.s % GRID
          if r == GRID - 1 then early = early + 1 elseif r ~= 0 then odd = odd + 1 end
        end
        local hidden = #hidden_notes(take, qs)
        if early > 0 or hidden > 0 then
          out[#out + 1] = { track = track, name = name, item = item, take = take, hidden = hidden,
                            early = odd == 0 and early or 0, odd = early > 0 and odd or 0 }
        end
      end
    end
  end
  return out
end

-- one item repaired (one plan entry), by the core: its notes a tick early onto the grid, those just
-- before it deleted
local function apply(p)
  local notes, item = {}, nil
  if p.early > 0 then
    for _, n in ipairs(score_notes(p.track)[p.take] or {}) do notes[#notes + 1] = n.id.index end
  end
  for i = 0, reaper.CountTrackMediaItems(p.track) - 1 do
    if reaper.GetTrackMediaItem(p.track, i) == p.item then item = i end
  end
  reaper.ScoreCore_LanesProfiles(HERE .. "MIDI Profiles\n" .. reaper.GetResourcePath() .. "/ScoreEditor/MIDI Profiles")
  local track = math.floor(reaper.GetMediaTrackInfo_Value(p.track, "IP_TRACKNUMBER") + 0.5) - 1
  if not reaper.ScoreCore_EditorAct(W.json({ id = ID, act = "onto_grid", track = track, item = item, notes = notes })) then
    error(reaper.ScoreCore_Error(), 0)
  end
end

local function main()
  local list = plan()
  local lines, todo = {}, {}
  for _, p in ipairs(list) do
    local parts = {}
    if p.early > 0 then parts[#parts + 1] = p.early .. (p.early > 1 and " notes" or " note") .. " a tick early, onto the beat" end
    if p.hidden > 0 then parts[#parts + 1] = p.hidden .. (p.hidden > 1 and " silent notes" or " silent note") .. " before the item, deleted" end
    if p.odd > 0 then parts[#parts + 1] = "its notes left where they are (" .. p.odd .. " others off the grid: played in?)" end
    lines[#lines + 1] = p.name .. ": " .. table.concat(parts, "; ")
    if p.early > 0 or p.hidden > 0 then todo[#todo + 1] = p end
  end
  if #todo == 0 then
    reaper.MB(#lines > 0 and table.concat(lines, "\n") or "Nothing to repair: no MIDI item has notes a tick off the beat or just before its start.", TITLE, 0)
    return
  end
  local msg = table.concat(lines, "\n") .. "\n\nRepair them? (One undo step: Edit > Undo puts them back.)"
  if reaper.MB(msg, TITLE, 4) ~= 6 then return end
  reaper.Undo_BeginBlock2(0)
  if reaper.PreventUIRefresh then reaper.PreventUIRefresh(1) end
  local ok, err = pcall(function() for _, p in ipairs(todo) do apply(p) end end)
  if reaper.PreventUIRefresh then reaper.PreventUIRefresh(-1) end
  reaper.Undo_EndBlock2(0, TITLE, -1)
  if reaper.UpdateArrange then reaper.UpdateArrange() end
  if not ok then reaper.MB("The repair stopped: " .. tostring(err) .. "\n\nEdit > Undo puts back what it changed.", TITLE, 0) end
end

if not REPAIR_NO_MAIN then main() end
return { plan = plan, apply = apply, main = main }
