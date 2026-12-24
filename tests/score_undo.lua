-- The editor's undo (score_core/src/undo.rs, ScoreCore_Undo) as a test's own edits in Lua use it: REAPER's
-- undo functions, and the setters whose writes a step keeps or that what the editor keeps of REAPER's
-- data must read again (reads.rs), handed to the core. (score/undo.lua's, which the script has no use
-- for since its frame is the core's: docs/HOSTS.md phase 7.) Installed when first required.
local U = {}
local PREFIX = "P_EXT:ScoreEditor."
local native = {}
local on = reaper.ScoreCore_Undo ~= nil

local function core(op, name, flags)
  local r = reaper.ScoreCore_Undo(op, name or "", flags or 0)
  if not (r and r >= 0) then error("undo: " .. op .. ": " .. tostring(reaper.ScoreCore_Error and reaper.ScoreCore_Error()), 0) end
  return r
end

-- (what a step touches besides the items: the tempo map and the tracks' settings 1, the project's
-- markers 8; a track's string and the project's stored values: below)
local TOUCH = { SetTempoTimeSigMarker = 1, DeleteTempoTimeSigMarker = 1, AddTempoTimeSigMarker = 1,
                SetMediaTrackInfo_Value = 1, InsertTrackAtIndex = 1, CreateTrackSend = 1, SetTrackSendInfo_Value = 1,
                AddProjectMarker = 8, AddProjectMarker2 = 8, DeleteProjectMarker = 8 }
if on then
  for _, name in ipairs({ "Undo_BeginBlock2", "Undo_EndBlock2", "Undo_OnStateChangeEx", "SetProjExtState",
                          "GetSetMediaTrackInfo_String", "GetSetMediaItemTakeInfo_String" }) do native[name] = reaper[name] end
  -- (a take or a track the Lua wrote to: read again, what the editor keeps of REAPER's data, reads.rs)
  local function wrote(obj, before) reaper.ScoreCore_Reads("wrote", obj, before) end
  reaper.Undo_BeginBlock2 = function() core("begin") end
  reaper.Undo_EndBlock2 = function(_, name, flags) core("end", name, flags or -1) end
  reaper.Undo_OnStateChangeEx = function(name, flags) core("point", name, flags or -1) end
  for name, flag in pairs(TOUCH) do
    local f = reaper[name]
    if f then reaper[name] = function(...) core("touch", "", flag); return f(...) end end
  end
  reaper.SetProjExtState = function(proj, section, key, value)
    if proj == 0 or proj == nil or proj == reaper.EnumProjects(-1, "") then
      return reaper.ScoreCore_UndoProject(section, key, value or "")
    end
    core("touch", "", 8)
    return native.SetProjExtState(proj, section, key, value)
  end
  reaper.GetSetMediaTrackInfo_String = function(track, key, value, set)
    if set and key:sub(1, #PREFIX) == PREFIX then
      value = value or ""
      return reaper.ScoreCore_UndoTrack(track, key:sub(#PREFIX + 1), value, 0) == 1, value
    end
    if not set then return native.GetSetMediaTrackInfo_String(track, key, value, set) end
    core("touch", "", 1)
    local before = reaper.GetProjectStateChangeCount(0)
    local a, b = native.GetSetMediaTrackInfo_String(track, key, value, set)
    wrote(track, before)
    return a, b
  end
  reaper.GetSetMediaItemTakeInfo_String = function(take, key, value, set)
    if not set then return native.GetSetMediaItemTakeInfo_String(take, key, value, set) end
    local before = reaper.GetProjectStateChangeCount(0)
    local a, b = native.GetSetMediaItemTakeInfo_String(take, key, value, set)
    wrote(take, before)
    return a, b
  end
end

-- what a step of this script's keeps, ending now (its flags): the items, and what else it touched
function U.flags() return 4 | (on and core("touched") or 0) end

return U
