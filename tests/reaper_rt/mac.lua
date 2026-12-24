-- Real-REAPER check of the Score Editor on macOS, run by mac.py (a throwaway -cfgfile config, never the
-- user's): the action opens the extension's editor, its window docked and floating, the mouse, the keys
-- through REAPER's event loop (its own shortcuts left out), a menu, the clipboard, closing. What's the user's
-- is done with ScoreView_Window's "user_..." ops (macos/score_mac/src/window.rs). Writes rt_out/results.txt.
local RES = reaper.GetResourcePath()
local OUT = RES .. "/rt_out/"
reaper.RecursiveCreateDirectory(OUT, 0)

local log, fails = {}, 0
local T0 = reaper.time_precise()
local function say(s) log[#log + 1] = string.format("%s  [%.1f s]", s, reaper.time_precise() - T0) end
local function check(label, ok, detail)
  if not ok then fails = fails + 1 end
  say((ok and "PASS " or "FAIL ") .. label .. (detail ~= nil and ("  (" .. tostring(detail) .. ")") or ""))
end
local function flush(final)
  local f = io.open(OUT .. "results.txt", "w")
  f:write(table.concat(log, "\n"), "\n")
  if final then f:write("FAILS: ", fails, "\n") end
  f:close()
end
local function saved()
  reaper.Main_SaveProjectEx(0, OUT .. "rt_test.rpp", 8)      -- (8: as the project's own file, so it counts as saved: quitting asks nothing)
end
local function finish()
  flush(true)
  if reaper.IsProjectDirty(0) ~= 0 then saved() end
  local f = io.open(OUT .. "done.txt", "w"); f:write("done\n"); f:close()
  reaper.Main_OnCommand(40004, 0)                             -- File: Quit REAPER
end
-- the window's state (its JSON), without taking the frame's keys and wheel ("state": no op of its own)
local function window(op)
  local text = reaper.ScoreView_Window(op or '{"op":"state"}')
  local t = {}
  for k, v in text:gmatch('"([%w_]+)":([^,}]+)') do
    if v == "true" then t[k] = true elseif v == "false" then t[k] = false else t[k] = tonumber(v) or v end
  end
  return t, text
end
local steps, next_at = {}, 0
local function step(wait, f) steps[#steps + 1] = { wait = wait, f = f } end
-- (REAPER in front and the focus in the window, as a click gives it: waited for, 8 s at most)
local function focused(tries)
  if window().focus then return end
  if tries == 0 then say("(another program kept the focus: the keys are REAPER's all the same)") return end
  window('{"op":"user_focus"}')
  table.insert(steps, 1, { wait = 0.4, f = function() focused(tries - 1) end })
end
local function run()
  local ok, err = pcall(function()
    if steps[1] and reaper.time_precise() >= next_at then
      local s = table.remove(steps, 1)
      s.f()
      flush()
      next_at = reaper.time_precise() + (steps[1] and steps[1].wait or 0.5)
    end
  end)
  if not ok then say("ERROR: " .. tostring(err)); fails = fails + 1; finish(); return end
  if #steps > 0 or reaper.time_precise() < next_at then reaper.defer(run) else finish() end
end

-- (code: macOS's of the key; chars: what it types, as JSON has it)
local function key(code, chars, keys, plain)
  window(string.format('{"op":"user_key","code":%d,"chars":"%s","plain":"%s","keys":%d}', code, chars, plain or chars, keys or 0))
end
local function mouse(s) window('{"op":"user_mouse",' .. s .. '}') end
local function chunk(text) return text and assert(load(text, "=core", "t", {}))() end
local function editor() return chunk(reaper.ScoreCore_EditorState()) end
local function picture(name) window('{"op":"user_picture","chars":"' .. OUT .. name .. '.png"}') end

say("REAPER " .. reaper.GetAppVersion())
check("the extension is loaded (ScoreCore_Run, ScoreView_Window)", reaper.ScoreCore_Run ~= nil and reaper.ScoreView_Window ~= nil)
if not reaper.ScoreCore_Run then finish() return end

reaper.InsertTrackAtIndex(0, true)
local tr = reaper.GetTrack(0, 0)
reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", "Flute", true)
local item = reaper.CreateNewMIDIItemInProj(tr, 0, reaper.TimeMap2_QNToTime(0, 32), false)
local take = reaper.GetActiveTake(item)
for i = 0, 31 do
  reaper.MIDI_InsertNote(take, false, false, reaper.MIDI_GetPPQPosFromProjQN(take, i), reaper.MIDI_GetPPQPosFromProjQN(take, i + 1),
                         0, 72 + (i * 5) % 12, 90, true)
end
reaper.MIDI_Sort(take)
reaper.SetOnlyTrackSelected(tr)
reaper.Undo_OnStateChange("the check's track")
local function pitches()
  local out = {}
  for i = 0, 5 do out[#out + 1] = select(7, reaper.MIDI_GetNote(take, i)) end
  return table.concat(out, " ")
end
local WAS = pitches()

local cmd = reaper.AddRemoveReaScript(true, 0, RES .. "/Scripts/ScoreEditor/Score Editor.lua", true)
check("the action registered", cmd ~= 0, cmd)
reaper.SetExtState("ScoreEditor", "window", "0 150 200 1000 620", false)
reaper.SetExtState("ScoreEditor", "palette", "1", false)
local scale

step(0.5, function() reaper.Main_OnCommand(cmd, 0) end)
step(2, function()
  local s, text = window()
  scale = s.scale or 1
  check("opened floating by its action, where it was, its inside as saved", s.open and s.dock == 0 and s.x == 150 and s.y == 200 and s.fw == 1000 and s.fh == 620, text)
  check("its size in pixels", s.w == 1000 * scale and s.h == 620 * scale, (s.w or "?") .. "x" .. (s.h or "?") .. " at " .. scale)
  check("the action's state on", reaper.GetToggleCommandStateEx(0, cmd) == 1)
  check("the score laid out, on its page, the view there", reaper.ScoreView_Attach() and #chunk(reaper.ScoreCore_Layout()).staves == 1
        and chunk(reaper.ScoreCore_Pages()).count == 1)
  check("no undo point of its own", reaper.Undo_CanUndo2(0) == "the check's track", reaper.Undo_CanUndo2(0))
  picture("floating")
end)
-- the keys: all the notes selected (Command+A), up a step, undone (Command+Z)
step(0.3, function() focused(20) end)
step(0.3, function() key(0, "a", 4) end)
step(0.5, function()
  key(126, [[\uF700]], 0)
end)
step(0.6, function()
  check("Command+A, Up: each a step higher", not (" " .. pitches()):find(" 72") and pitches() ~= WAS, WAS .. " -> " .. pitches())
  key(6, "z", 4)
end)
step(0.6, function()
  check("Command+Z: undone", pitches() == WAS, pitches())
  key(45, "n", 0)                                             -- (N: note input; REAPER's own shortcut left out)
end)
step(0.4, function()
  check("N: note input", editor().input == true, tostring(editor().input))
  key(53, [[\u001b]], 0)
end)
step(0.4, function()
  check("Esc: note input ended, the window still open", not editor().input and window().open)
  key(49, " ", 0)
end)
step(0.6, function() check("Space: playing", reaper.GetPlayState() & 1 == 1); key(49, " ", 0) end)
-- (a shortcut of REAPER's alone: Command+T, a track inserted)
step(0.3, function() key(17, "t", 4) end)
step(0.4, function() check("Command+T: REAPER's shortcut left out", reaper.CountTracks(0) == 1, reaper.CountTracks(0)) end)
-- the mouse: the third note clicked (where a page's zoom of 9 has it at two pixels a point), then moved alone
local at = { 448.5, 203 }
step(0.5, function()
  check("Space: stopped", reaper.GetPlayState() & 1 == 0)
  mouse(string.format('"x":%d,"y":%d,"button":"left","down":true', at[1] * scale, at[2] * scale))
end)
step(0.3, function()
  local s = window()
  check("the left button seen down, where it was pressed", s.cap & 1 == 1 and s.mx == math.floor(at[1] * scale + 0.5), s.cap .. " at " .. s.mx .. "," .. s.my)
  mouse('"button":"left","down":false')
end)
step(0.4, function() key(126, [[\uF700]], 8) end)
step(0.6, function() check("the note clicked, Shift+Up: it alone a semitone higher", pitches() == "72 77 83 75 80 73", pitches()); key(6, "z", 4) end)
step(0.6, function()
  check("...undone", pitches() == WAS, pitches())
  window('{"op":"user_menu","pick":3}')
  local r = reaper.ScoreView_ShowMenu(300, 300, "one|>more|two|<three\tCtrl+T|four")
  check("a menu: the item picked in its submenu", r == 3, r)
  window('{"op":"user_menu","pick":0}')
  r = reaper.ScoreView_ShowMenu(300, 300, "one|two")
  check("...closed: none", r == 0, r)
end)
step(0.3, function() check("...let go", window().cap & 1 == 0); mouse('"free":true'); picture("after") end)
step(0.1, function()
  local before = reaper.ScoreView_GetClipboard()
  check("the clipboard: set and read", reaper.ScoreView_SetClipboard("7/8 é乐") and reaper.ScoreView_GetClipboard() == "7/8 é乐")
  reaper.ScoreView_SetClipboard(before)
end)
-- the ribbon's menu, through the editor: Score, its tab pressed again
step(0.3, function()
  reaper.SetExtState("ScoreEditor", "ribbon_tab", "score", false)
  mouse(string.format('"x":%d,"y":%d,"button":"left","down":true', 80 * scale, 15 * scale))
end)
step(0.3, function() mouse('"button":"left","down":false') end)
step(0.4, function() check("the ribbon's Score tab clicked: shown", editor().ribbon_tab == "score", editor().ribbon_tab); mouse('"free":true') end)
-- docked, floated again
step(0.2, function() window('{"op":"dock"}') end)
step(1.5, function()
  local s, text = window()
  check("docked: shown in a docker, with a size", s.open and s.dock & 1 == 1 and s.visible and s.w > 100 and s.h > 20, text)
  check("...the view in it", reaper.ScoreView_Attach())
  picture("docked")
  focused(20)
end)
step(0.4, function() key(0, "a", 4) end)
step(0.5, function() key(126, [[\uF700]], 0) end)
step(0.6, function() check("...Up in it: each a step higher", pitches() ~= WAS, pitches()); key(6, "z", 4) end)
step(0.6, function() check("...undone", pitches() == WAS); window('{"op":"dock"}') end)
step(1, function()
  local s, text = window()
  check("floated again where it was", s.open and s.dock & 1 == 0 and s.x == 150 and s.y == 200 and s.fw == 1000 and s.fh == 620, text)
end)
-- closed by its close box, opened, closed by its action
step(0.2, function() window('{"op":"user_close"}') end)
step(0.8, function()
  check("closed by its close box; the action's state off", not window().open and reaper.GetToggleCommandStateEx(0, cmd) == 0)
  check("its place saved", reaper.GetExtState("ScoreEditor", "window") == "0 150 200 1000 620", reaper.GetExtState("ScoreEditor", "window"))
  reaper.SetExtState("ScoreEditor", "window", "1 150 200 1000 620", false)
  reaper.Main_OnCommand(cmd, 0)
end)
step(1.5, function()
  local s, text = window()
  check("opened again, docked", s.open and s.dock & 1 == 1 and reaper.ScoreView_Attach(), text)
  window('{"op":"user_close"}')
end)
step(0.8, function() check("closed in the docker", not window().open and reaper.GetToggleCommandStateEx(0, cmd) == 0); reaper.Main_OnCommand(cmd, 0) end)
step(1.2, function() check("opened", window().open); reaper.Main_OnCommand(cmd, 0) end)
step(0.6, function()
  check("closed by its action run again", not window().open and reaper.GetToggleCommandStateEx(0, cmd) == 0)
  local f = io.open(RES .. "/ScoreEditor/port.log")
  check("nothing in the editor's log", f == nil, f and f:read("a"))
  reaper.Main_OnCommand(cmd, 0)                              -- (left open: REAPER quits with it)
end)
step(1, saved)
step(1.5, function()
  check("a second after a save, the editor open: nothing changed in the project", reaper.IsProjectDirty(0) == 0, reaper.Undo_CanUndo2(0))
  check("open as REAPER quits", window().open)
end)
reaper.defer(run)
