-- What the script takes of the score the native core laid out (core/score_core: the model, the
-- layout, the pages; frame.rs says when): the layout's small tables and the pages. The layout's hits
-- and markings stay in the core, the markings selected asked for by their places and kept here one
-- table each per layout (the editor compares them).
local PT = require("score.port")
local C = {}

-- the layout as it now is (its small tables: height, width, left, staves, measures, mticks, timemap;
-- a staff's track, a note's take named by their pointers) and its pages
function C.layout()
  local lay = PT.chunk(reaper.ScoreCore_Layout(), "ScoreCore_Layout")
  lay.core, lay._marks = true, {}
  return lay, PT.chunk(reaper.ScoreCore_Pages(), "ScoreCore_Pages")
end

-- the markings at these places, in that order, one table each per layout: those not seen yet asked for at
-- once
function C.marks(lay, list)
  local missing = {}
  for _, i in ipairs(list) do if not lay._marks[i] then missing[#missing + 1] = i end end
  if #missing > 0 then
    for _, t in ipairs(PT.chunk(reaper.ScoreCore_Marks(table.concat(missing, " ")), "ScoreCore_Marks")) do lay._marks[t.i] = t end
  end
  local out = {}
  for k, i in ipairs(list) do out[k] = lay._marks[i] end
  return out
end

return C
