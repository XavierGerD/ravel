-- The editor's actions done without the editor (ScoreCore_EditorAct), for the tests of what they
-- write: on a project's tracks as if its score showed them, with no layout of it (a note is in C
-- major, its dynamic on its track's staff). act(tracks, name, facts): the act's name and facts as
-- actions.rs lists them; the notes selected are the MIDI's
local W = require("score.wire")
local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])") or ""
local Q = package.loaded.score_query or dofile(HERE .. "score_query.lua")

return function(tracks, name, facts)
  local keys = {}
  for i, tr in ipairs(tracks) do
    keys[i] = "test " .. i
    assert(reaper.ScoreCore_SetInput(keys[i], W.json({ name = keys[i], guid = reaper.GetTrackGUID(tr) })) == 1, "act: a track's input")
  end
  reaper.ScoreCore_SetOrder(table.concat(keys, "\n"))
  Q.give_profiles()
  local op = { id = 4242, act = name, shown = true }
  for k, v in pairs(facts or {}) do op[k] = v end
  if not reaper.ScoreCore_EditorAct(W.json(op)) then error("act: " .. reaper.ScoreCore_Error(), 0) end
end
