-- A core function's answer (a Lua chunk) as its value; an error when it failed.
local P = {}

function P.chunk(text, what)
  if not text then error(what .. ": " .. tostring(reaper.ScoreCore_Error and reaper.ScoreCore_Error()), 0) end
  return assert(load(text, "=core", "t", {}))()
end

return P
