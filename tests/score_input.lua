-- Notes and rests put in as note input does, without the editor's window (core/score_core/src/
-- input_acts.rs), for the tests of what they do to a project: the track laid out on its own by the
-- core, the caret put on it, the value and the voice set, then a letter's act, or "0"'s.
--   note(track, tick, ticks, pitch, o): a note over what's there (pitch: a white key's); o: { voice = 2 }
--     (it joins what's there), { grace = true } (a grace note before the tick)
--   rest(track, tick, ticks, o): a rest; o: { part = 1 or 2 }, a grand staff's staff (its upper one)
local W = require("score.wire")
local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])") or ""
local Q = package.loaded.score_query or dofile(HERE .. "score_query.lua")
local ID = 4243
local LETTER = { [0] = "c", [2] = "d", [4] = "e", [5] = "f", [7] = "g", [9] = "a", [11] = "b" }

local function set(k, v)
  local kind = type(v) == "number" and 1 or type(v) == "boolean" and 2 or 0
  assert(reaper.ScoreCore_EditorSet(k, kind == 2 and (v and 1 or 0) or v or 0, kind, ID) ~= 0, "input: " .. k)
end

local function enter(track, tick, ticks, o, act, facts)
  local staff
  for i, s in ipairs(Q.lay(ID).staves) do
    if s.track == Q.name_of(track) and (s.grand_part or 1) == (o.part or 1) then staff = i end
  end
  assert(staff, "input: the track isn't in the score")
  for k, v in pairs({ input = true, caret = tick, caret_staff = staff, dur = ticks, dots = 0, last_pitch = facts.pitch or 72 }) do set(k, v) end
  set("tuplet"); set("voice", o.voice); set("grace_next", o.grace or false)
  local r = reaper.ScoreCore_EditorAct(W.json({ id = ID, act = act, shown = true, letter = facts.letter }))
  if not r then error("input: " .. reaper.ScoreCore_Error(), 0) end
  local said = load(reaper.ScoreCore_EditorState())().message
  if said then error("input: " .. said, 0) end
end

return {
  note = function(track, tick, ticks, pitch, o)
    enter(track, tick, ticks, o or {}, "letter", { pitch = pitch, letter = assert(LETTER[pitch % 12], "input: a black key") })
  end,
  rest = function(track, tick, ticks, o) enter(track, tick, ticks, o or {}, "rest", {}) end,
}
