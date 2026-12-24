-- Probe (docs/HOSTS.md phase 5 step 2): what REAPER's gfx does for a script that opens no gfx
-- window, as the editor does in the extension's own window. Text measured, text and lines drawn
-- into images and scanned, an image loaded and copied: the same with no window, with one, and after
-- it's gone. gfx.w, gfx.h and the mouse's fields keep what the script sets, across frames.
--   tests/reaper_rt/run.ps1 -Driver probe_nogfx.lua
-- Writes rt_out/results.txt. REAPER 7.86 (2026-12-09): all the same each way; the values kept.
local RES = reaper.GetResourcePath()
local OUT = RES .. "/rt_out/"
local SE = RES .. "/Scripts/ScoreEditor/"
reaper.RecursiveCreateDirectory(OUT, 0)
local log = {}
local function say(...) local t = {} for i = 1, select("#", ...) do t[#t + 1] = tostring(select(i, ...)) end log[#log + 1] = table.concat(t, " ") end
local function flush(final)
  local f = io.open(OUT .. "results.txt", "w"); f:write(table.concat(log, "\n"), "\n"); f:close()
  if final then
    local d = io.open(OUT .. "done.txt", "w"); d:write("done\n"); d:close()
    reaper.Main_SaveProjectEx(0, OUT .. "rt_test.rpp", 0)
    reaper.Main_OnCommand(40004, 0)
  end
end
local function try(label, f)
  local ok, a, b, c, d = pcall(f)
  if ok then say(label, "=", a, b, c, d) else say(label, "ERROR", a) end
end

-- ink: pixels drawn dark over white, in an image (gfx.getpixel reads at gfx.x, gfx.y)
local function ink(slot, face, size, s)
  gfx.setimgdim(slot, 0, 0)
  gfx.setimgdim(slot, 120, 120)
  gfx.dest = slot
  gfx.mode, gfx.a = 0, 1
  gfx.set(1, 1, 1, 1)
  gfx.rect(0, 0, 120, 120, 1)
  gfx.set(0, 0, 0, 1)
  gfx.setfont(1, face, size)
  gfx.x, gfx.y = 10, 10
  gfx.drawstr(s)
  local n = 0
  for y = 0, 119 do for x = 0, 119 do gfx.x, gfx.y = x, y; if gfx.getpixel() < 0.5 then n = n + 1 end end end
  local w, h = gfx.measurestr(s)
  gfx.dest = -1
  return n, w, h
end
local function lines(prefix)
  try(prefix .. " Arial 'X' 30: ink, w, h", function() return ink(1012, "Arial", 30, "X") end)
  try(prefix .. " Leland notehead 40", function() return ink(1012, "Leland", 40, utf8.char(0xE0A4)) end)
  try(prefix .. " Leland gClef 60", function() return ink(1012, "Leland", 60, utf8.char(0xE050)) end)
  try(prefix .. " a line into an image: on it, off it", function()
    gfx.setimgdim(1013, 20, 20); gfx.dest = 1013; gfx.set(1, 1, 1, 1); gfx.rect(0, 0, 20, 20, 1)
    gfx.set(0, 0, 0, 1); gfx.line(0, 10, 19, 10)
    gfx.x, gfx.y = 5, 10; local r = gfx.getpixel(); gfx.x, gfx.y = 5, 3; local r2 = gfx.getpixel(); gfx.dest = -1; return r, r2
  end)
  try(prefix .. " an image copied into another: a pixel", function()
    gfx.setimgdim(1014, 32, 32); gfx.dest = 1014
    gfx.blit(1013, 1, 0, 0, 0, 20, 20, 0, 0, 20, 20)
    gfx.x, gfx.y = 5, 10; local r = gfx.getpixel(); gfx.dest = -1; return r
  end)
end

say("REAPER", reaper.GetAppVersion())
try("no window: gfx.w, gfx.h, getchar()", function() return gfx.w, gfx.h, gfx.getchar() end)
lines("no window:")
try("no window: drawn on the window (dest -1), gfx.update", function() gfx.set(1, 1, 1, 1); gfx.rect(0, 0, 10, 10, 1); gfx.update(); return "ok" end)
try("no window: gfx.w, h, mouse_x, y, cap, wheel set", function()
  gfx.w, gfx.h, gfx.mouse_x, gfx.mouse_y, gfx.mouse_cap, gfx.mouse_wheel = 777, 333, 12, 34, 5, 120
  gfx.getchar()
  return gfx.w, gfx.h, gfx.mouse_x .. " " .. gfx.mouse_y, gfx.mouse_cap .. " " .. gfx.mouse_wheel
end)
flush(false)
local n = 0
local function later()
  n = n + 1
  if n < 4 then reaper.defer(later) return end
  try("no window, 3 frames later: gfx.w, h, mouse_x, y, cap, wheel", function()
    return gfx.w, gfx.h, gfx.mouse_x .. " " .. gfx.mouse_y, gfx.mouse_cap .. " " .. gfx.mouse_wheel
  end)
  gfx.init("probe", 300, 200, 0, 50, 50)
  lines("with a window:")
  gfx.quit()
  lines("after it's gone:")
  flush(true)
end
reaper.defer(later)
