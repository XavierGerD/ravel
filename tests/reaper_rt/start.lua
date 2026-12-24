-- Real-REAPER check of the extension alone, as Ravel's package installs it (hosts/reaper/installer/macos), run by
-- "mac.py start.lua" in a throwaway config with no script of the editor's and an older install's startup block: its
-- action is REAPER's, the editor opens as REAPER starts, once, its button is on the toolbar. Writes rt_out/results.txt.
local RES = reaper.GetResourcePath()
local OUT = RES .. "/rt_out/"
reaper.RecursiveCreateDirectory(OUT, 0)
local log, fails = {}, 0
local function check(label, ok, detail)
  if not ok then fails = fails + 1 end
  log[#log + 1] = (ok and "PASS " or "FAIL ") .. label .. (detail ~= nil and ("  (" .. tostring(detail) .. ")") or "")
end
local function finish()
  local f = io.open(OUT .. "results.txt", "w"); f:write(table.concat(log, "\n"), "\nFAILS: ", fails, "\n"); f:close()
  f = io.open(OUT .. "done.txt", "w"); f:write("done\n"); f:close()
  reaper.Main_OnCommand(40004, 0)                             -- File: Quit REAPER
end
local function open() return reaper.ScoreView_Window('{"op":"state"}'):find('"open":true', 1, true) ~= nil end

check("the extension is loaded", reaper.ScoreCore_Run ~= nil)
if not reaper.ScoreCore_Run then finish() return end
local cmd = reaper.NamedCommandLookup("_RAVEL_SCORE_EDITOR")
check("its action is REAPER's, by its name", cmd ~= 0 and reaper.ReverseNamedCommandLookup(cmd) == "RAVEL_SCORE_EDITOR", cmd)
check("...in the action list", reaper.kbd_getTextFromCmd(cmd, 0) == "Ravel: Open/close the score editor", reaper.kbd_getTextFromCmd(cmd, 0))
reaper.ScoreCore_Startup(41)                                  -- (an older install's block: nothing more happens)

local steps = {
  { 3, function()
    check("the editor opened as REAPER started", open())
    check("the action's state on", reaper.GetToggleCommandStateEx(0, cmd) == 1, reaper.GetToggleCommandStateEx(0, cmd))
    check("its button on the toolbar", reaper.ScoreEditor_ToolbarButton(cmd, true) == 1)
    check("...no button for an older install's action", reaper.ScoreEditor_ToolbarButton(41, false) == 0)
    reaper.Main_OnCommand(cmd, 0)
  end },
  { 1, function()
    check("its action run: closed, its state off", not open() and reaper.GetToggleCommandStateEx(0, cmd) == 0)
    reaper.Main_OnCommand(cmd, 0)
  end },
  { 1.5, function()
    check("run again: open", open() and reaper.GetToggleCommandStateEx(0, cmd) == 1)
    local f = io.open(RES .. "/ScoreEditor/port.log")
    check("nothing in the editor's log", f == nil, f and f:read("a"))
  end },
}
local at = reaper.time_precise() + steps[1][1]
local function run()
  if reaper.time_precise() >= at then
    local ok, err = pcall(table.remove(steps, 1)[2])
    if not ok then check("no error", false, err); steps = {} end
    if #steps == 0 then finish() return end
    at = reaper.time_precise() + steps[1][1]
  end
  reaper.defer(run)
end
run()
