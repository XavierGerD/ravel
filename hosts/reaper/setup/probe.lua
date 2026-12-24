-- Runs in a throwaway REAPER (default settings) for setup_button.ps1: lists every shortcut of the
-- main section, then opens "Customize menus/toolbars" so the default main toolbar can be exported.
-- Quits when setup_button.ps1 writes probe_out/quit.txt.
local OUT = reaper.GetResourcePath() .. "/probe_out/"
reaper.RecursiveCreateDirectory(OUT, 0)
local function write(name, s) local f = io.open(OUT .. name, "w"); f:write(s); f:close() end

local log, customize = {}, nil
local ok, err = pcall(function()
  local sec = reaper.SectionFromUniqueID(0)
  local lines = {}
  for i = 0, 100000 do
    local cmd, name = reaper.kbd_enumerateActions(sec, i)
    if not cmd or cmd == 0 then break end
    if name and name:lower():find("customize menus", 1, true) then customize = customize or cmd end
    for k = 0, reaper.CountActionShortcuts(sec, cmd) - 1 do
      local okd, _, desc = pcall(reaper.GetActionShortcutDesc, sec, cmd, k, "")
      if not (okd and desc) then _, desc = reaper.GetActionShortcutDesc(sec, cmd, k) end
      lines[#lines + 1] = tostring(desc) .. "\t" .. cmd .. "\t" .. tostring(name)
    end
  end
  write("shortcuts.txt", table.concat(lines, "\n") .. "\n")
  log[#log + 1] = "shortcuts: " .. #lines .. ", customize command: " .. tostring(customize)
end)
if not ok then log[#log + 1] = "error: " .. tostring(err) end
write("ready.txt", table.concat(log, "\n") .. "\n")

-- the dialog may be modal: open it from the next defer cycle, after ready.txt is written
local opened = false
local function wait()
  if not opened then
    opened = true
    reaper.Main_OnCommand(customize or 40905, 0)
  end
  local f = io.open(OUT .. "quit.txt", "r")
  if f then f:close(); reaper.Main_OnCommand(40004, 0) return end   -- File: Quit REAPER
  reaper.defer(wait)
end
reaper.defer(wait)
