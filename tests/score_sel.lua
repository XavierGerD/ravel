-- The notes' selection of some tracks' MIDI, by REAPER's own calls, for the tests: the editor's is the
-- core's (core/score_core/src/select_acts.rs). A note is { take, index }.
local SEL = {}

-- the tracks' MIDI takes
function SEL.takes(tracks)
  local out = {}
  for _, tr in ipairs(tracks) do
    for i = 0, reaper.CountTrackMediaItems(tr) - 1 do
      local take = reaper.GetActiveTake(reaper.GetTrackMediaItem(tr, i))
      if take and reaper.TakeIsMIDI(take) then out[#out + 1] = take end
    end
  end
  return out
end
-- the notes selected on them
function SEL.selected(tracks)
  local out = {}
  for _, take in ipairs(SEL.takes(tracks)) do
    local i = reaper.MIDI_EnumSelNotes(take, -1)
    while i >= 0 do
      out[#out + 1] = { take = take, index = i }
      i = reaper.MIDI_EnumSelNotes(take, i)
    end
  end
  return out
end
-- these notes selected, and only them
function SEL.select(tracks, refs)
  for _, take in ipairs(SEL.takes(tracks)) do reaper.MIDI_SelectAll(take, false) end
  for _, r in ipairs(refs) do reaper.MIDI_SetNote(r.take, r.index, true, nil, nil, nil, nil, nil, nil, true) end
end

return SEL
