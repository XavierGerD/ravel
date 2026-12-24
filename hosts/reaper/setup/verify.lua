-- Runs in a throwaway REAPER that has copies of the user's updated reaper-kb.ini / reaper-menu.ini:
-- reports the Score Editor action's shortcuts (verify_out/result.txt), then waits for quit.txt
-- (setup_button.ps1 takes a screenshot of the main toolbar in between).
local RES = reaper.GetResourcePath()
local OUT = RES .. "/verify_out/"
reaper.RecursiveCreateDirectory(OUT, 0)
local f = io.open(RES .. "/verify_cmd.txt", "r")
local name = f and f:read("l") or ""
if f then f:close() end
local out = {}
local ok, err = pcall(function()
  local cmd = reaper.NamedCommandLookup(name)
  out[#out + 1] = "command " .. name .. " -> " .. tostring(cmd)
  local sec = reaper.SectionFromUniqueID(0)
  for k = 0, reaper.CountActionShortcuts(sec, cmd) - 1 do
    local okd, _, desc = pcall(reaper.GetActionShortcutDesc, sec, cmd, k, "")
    if not (okd and desc) then _, desc = reaper.GetActionShortcutDesc(sec, cmd, k) end
    out[#out + 1] = "shortcut " .. tostring(desc)
  end
end)
if not ok then out[#out + 1] = "error " .. tostring(err) end
local w = io.open(OUT .. "result.txt", "w"); w:write(table.concat(out, "\n") .. "\n"); w:close()
local function wait()
  local q = io.open(OUT .. "quit.txt", "r")
  if q then q:close(); reaper.Main_OnCommand(40004, 0) return end
  reaper.defer(wait)
end
reaper.defer(wait)
