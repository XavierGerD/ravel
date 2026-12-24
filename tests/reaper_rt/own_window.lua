-- Real-REAPER check of the editor's own window (docs/HOSTS.md phase 5 step 2, chunks 1 to 5),
-- with the score view's extension loaded:
--   cd hosts/reaper/score_view; cargo build --release
--   tests/reaper_rt/run.ps1 -Driver own_window.lua -Plugins hosts/reaper/score_view/target/release/reaper_score_view.dll
-- (Not run since the editor is the extension's own, 2026-12-23: HAND_CHECKS.md, Windows.)
-- The editor opens the extension's window docked,
-- with no gfx window, the view drawing the pages in it; closed as its close box closes it, it's
-- gone; the extension's window opened floating and closed. With SE_OWN_FLOATING=1 in run.ps1's
-- environment, the editor opens it floating instead, at its saved place and size (a run of its own:
-- the editor can't be run twice in one script). Writes rt_out/results.txt.
local RES = reaper.GetResourcePath()
local OUT = RES .. "/rt_out/"
local SE = RES .. "/Scripts/ScoreEditor/"
reaper.RecursiveCreateDirectory(OUT, 0)
package.path = SE .. "?.lua;" .. package.path

local log, fails = {}, 0
local function say(s) log[#log + 1] = s end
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
local function finish()
  flush(true)
  reaper.Main_SaveProjectEx(0, OUT .. "rt_test.rpp", 8)
  local f = io.open(OUT .. "done.txt", "w"); f:write("done\n"); f:close()
  reaper.Main_OnCommand(40004, 0)                            -- File: Quit REAPER
end

-- (an answer of the extension's, JSON, as a table)
local function json(text) return assert(load("return " .. text:gsub('"([%w_]+)":', "%1="):gsub("%[", "{"):gsub("%]", "}"), "=window", "t", {}))() end
local function window(op) return json(reaper.ScoreView_Window(op or '{"op":"frame"}')) end

-- (chunk 2) the view's dump: it covers the window, the window's drawing (the overlay's W) holds
-- the ribbon's tabs and buttons, and (palette: a window tall enough to show it) the palette's
-- glyphs in the music font. The dump stays in rt_out (examples/render draws it into a PNG).
local function unhex(h) return (h:gsub("%x%x", function(c) return string.char(tonumber(c, 16)) end)) end
local function covers(label, path, s, palette)
  check(label .. ": the view's dump", reaper.ScoreView_Dump(path), path)
  local f = io.open(path, "r")
  local text = f and f:read("a") or ""
  if f then f:close() end
  local fw, fh = text:match("\n@window %-?%d+ %-?%d+ (%d+) (%d+)")
  check(label .. ": the view covers the window (its frame the window's inside)", fw and tonumber(fw) == s.w and tonumber(fh) == s.h,
        tostring(fw) .. "x" .. tostring(fh) .. " for " .. s.w .. "x" .. s.h)
  local w = (text:match("\n@overlay\n(.-)\n@view") or ""):match("W\n(.*)$") or ""
  local seen, n = {}, 0
  for hex in w:gmatch("T %S+ %S+ %S+ %S+ %S+ %S+ (%x+)") do seen[unhex(hex)] = true end
  for _ in w:gmatch("E Leland ") do n = n + 1 end
  local tabs = seen.View and seen.Score and seen.Layout and seen.Filter
  check(label .. ": the ribbon's tabs drawn in the window (the overlay's W)", tabs, #w .. " characters")
  if palette then check(label .. ": the palette's glyphs drawn in the music font", n >= 20, n) end
end

-- ---- the steps, a frame apart (each waits until its time) ----
local steps, t0 = {}, reaper.time_precise()
local function step(at, f) steps[#steps + 1] = { at = at, f = f } end
local function run()
  local ok, err = pcall(function()
    local s = steps[1]
    if s and reaper.time_precise() - t0 >= s.at then
      table.remove(steps, 1)
      s.f()
      flush()
    end
  end)
  if not ok then say("ERROR: " .. tostring(err)); finish(); return end
  if #steps > 0 then reaper.defer(run) else finish() end
end

say("REAPER " .. reaper.GetAppVersion())
check("the extension is loaded (ScoreView_Window)", reaper.ScoreView_Window ~= nil)
if not reaper.ScoreView_Window then finish() return end

-- a flute's line of quarter notes, the track selected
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
reaper.SetExtState("ScoreEditor", "window", "1 40 40 1000 420", false)   -- (docked in docker 0)
reaper.UpdateArrange()

if os.getenv("SE_OWN_FLOATING") == "1" then
-- the editor floating, at its saved place and size
step(0, function()
  reaper.SetExtState("ScoreEditor", "window", "0 150 120 900 400", false)
  dofile(SE .. "Score Editor.lua")
  check("no gfx window made: gfx.getchar() is -1", gfx.getchar() == -1, gfx.getchar())
  local s = window()
  check("opened floating", s.open and s.dock & 1 == 0, s.dock)
end)
step(2.5, function()
  local s = window()
  say(string.format("floating: %d,%d %dx%d (inside), view frames %d", s.x or -1, s.y or -1, s.fw or -1, s.fh or -1, s.painted or -1))
  check("floating: at its place, its inside as saved", s.open and s.x == 150 and s.y == 120 and s.fw == 900 and s.fh == 400,
        (s.x or "-") .. "," .. (s.y or "-") .. " " .. (s.fw or "-") .. "x" .. (s.fh or "-"))
  check("floating: the view drew in it", (s.painted or 0) > 0, s.painted)
  covers("floating", OUT .. "own_window_floating_dump.txt", s, true)
  local saved = reaper.GetExtState("ScoreEditor", "window")
  check("floating: its state saved as the editor's window", saved == "0 150 120 900 400", saved)
end)
else
-- 1. docked
step(0, function()
  dofile(SE .. "Score Editor.lua")
  check("no gfx window made: gfx.getchar() is -1", gfx.getchar() == -1, gfx.getchar())
  local s = window()
  check("the extension's window open", s.open == true)
  check("docked, in docker 0", s.open and s.dock & 1 == 1 and s.dock >> 8 == 0, s.dock)
end)
step(2.5, function()
  local s = window()
  say(string.format("window: %dx%d, scale %s, dock %d, shown %s, view frames %d", s.w or -1, s.h or -1, tostring(s.scale),
                    s.dock or -1, tostring(s.visible), s.painted or -1))
  check("shown, with a size (a fresh config's docker is short)", s.open and s.visible and s.w > 100 and s.h > 20, (s.w or "-") .. "x" .. (s.h or "-"))
  check("the score view drew in it", (s.painted or 0) > 0, s.painted)
  local path = OUT .. "own_window_dump.txt"
  check("the view has the pages (its dump)", reaper.ScoreView_Dump(path), path)
  local f = io.open(path, "r")
  local text = f and f:read("a") or ""
  if f then f:close() end
  local lines = select(2, text:gsub("\n@line ", ""))
  check("the pages and their lines in the view", text:find("^@scene\nG ") ~= nil and lines > 0, lines .. " lines")
  covers("docked", path, s, false)
  check("no gfx window still", gfx.getchar() == -1)
  window('{"op":"user_close"}')                               -- (as its close box closes it)
end)
-- 2. closed: gone
step(3.5, function()
  local s = window()
  check("closed by its close box: gone", s.open == false)
end)
-- 3. the extension's floating window alone (no editor: nothing acts on its mouse), its mouse
-- (chunk 3: buttons and the wheel posted as the user's, a frame's answer read a step later; its
-- place is the real cursor's, so only its kind is checked), then closed by the script
local function mouse(m) window('{"op":"user_mouse",' .. m .. '}') end
step(3.7, function()
  local s = window('{"op":"open","title":"Probe","dock":0,"x":200,"y":200,"w":500,"h":300}')
  check("floating alone: open, floating", s.open and s.dock & 1 == 0, s.dock)
  check("floating alone: no button, no wheel", s.cap & 67 == 0 and s.wheel == 0 and s.hwheel == 0, s.cap)
  check("floating alone: the mouse's place answered", math.type(s.mx) == "integer" and math.type(s.my) == "integer", tostring(s.mx))
  mouse('"button":"left","down":true')
end)
step(3.9, function()
  local s = window()
  check("mouse: the left button held", s.cap & 1 == 1, s.cap)
  check("mouse: a press takes the focus", s.focus == true, tostring(s.focus))
  s = window()
  check("mouse: still held the next frame", s.cap & 1 == 1, s.cap)
  mouse('"button":"left","down":false')
end)
step(4.1, function()
  local s = window()
  check("mouse: let go", s.cap & 1 == 0, s.cap)
  mouse('"button":"right","down":true'); mouse('"button":"right","down":false')
end)
step(4.3, function()
  local s = window()
  check("mouse: a click within a frame seen by it", s.cap & 2 == 2, s.cap)
  s = window()
  check("mouse: ... and gone the next", s.cap & 2 == 0, s.cap)
  mouse('"wheel":240'); mouse('"hwheel":-120'); mouse('"button":"middle","down":true')
end)
step(4.5, function()
  local s = window()
  check("mouse: the wheel turned since the last frame (240, across -120)", s.wheel == 240 and s.hwheel == -120, s.wheel .. " " .. s.hwheel)
  check("mouse: the middle button", s.cap & 64 == 64, s.cap)
  s = window()
  check("mouse: the wheel taken by the frame", s.wheel == 0 and s.hwheel == 0, s.wheel)
  mouse('"button":"middle","down":false')
end)
-- 4. its keys (chunk 4): typed as the user's through REAPER's loop (its accelerator hooks, then the
-- window; the characters made by REAPER's TranslateMessage from the thread's keys), the frames'
-- keys read a step later, each with gfx.mouse_cap's Ctrl (4), Shift (8), Alt (16) when held. Keys
-- posted together share the modifiers set last (REAPER reads the thread's keys as it handles them),
-- and a character comes after the keys posted with it (typed, it comes before the next key), so a
-- row's keys have the same modifiers, and a key with a character comes last
local function key(k) window('{"op":"user_key",' .. k .. '}') end
local function let_go() window('{"op":"user_keys","ctrl":false,"shift":false,"alt":false}') end
local function typed(codes_only)
  local got = {}
  for _ = 1, 16 do
    local s = window()
    if s.key == 0 then break end
    local m = s.cap & 28
    got[#got + 1] = tostring(s.key) .. ((m ~= 0 and not codes_only) and ("/" .. m) or "")
  end
  return table.concat(got, " ")
end
local U = 0x75000000                                         -- ('u' << 24: a character past 255)
local KEYS = {
  { "a", { '"vk":65' }, "97" },
  { "Shift+H", { '"vk":72,"shift":true' }, "72/8" },
  { "Ctrl+Z", { '"vk":90,"ctrl":true' }, "26/4" },
  { "Ctrl+Shift+B", { '"vk":66,"ctrl":true,"shift":true' }, "2/12" },
  { "Left, Delete, Enter, Esc, Backspace, Tab, Home, F2 (each once)",
    { '"vk":37', '"vk":46', '"vk":13', '"vk":27', '"vk":8', '"vk":9', '"vk":36', '"vk":113' },
    "1818584692 6579564 13 27 8 9 1752132965 26162" },
  { "Ctrl+1 (the digit, from its key: no character comes for it)", { '"vk":49,"ctrl":true' }, "49/4" },
  { "Ctrl+Shift+2", { '"vk":50,"ctrl":true,"shift":true' }, "50/12" },
  { "Ctrl+Alt+1 (first the digit; a character AltGr types may follow)", { '"vk":49,"ctrl":true,"alt":true' }, "49/20", true },
  { "Alt+3", { '"vk":51,"alt":true' }, "51/16" },
  { "Alt+F (a letter with Alt: + 256)", { '"vk":70,"alt":true' }, "326/16" },
  { "Ctrl+1 held (its repeats: nothing)", { '"vk":49,"ctrl":true,"repeat":true' }, "" },
  { "j held (its repeats: each)", { '"vk":74', '"vk":74,"repeat":true' }, "106 106" },
  { "/ as this keyboard's layout types it", { '"char":"/"' }, "47", false, true },
  { ".", { '"char":"."' }, "46", false, true },
  { "+", { '"char":"+"' }, "43", false, true },
  { "-", { '"char":"-"' }, "45", false, true },
  { "a euro sign; a character in two halves (U+1F3B5)", { '"wm_char":8364', '"wm_char":55356', '"wm_char":57269' },
    (U + 0x20AC) .. " " .. (U + 0x1F3B5) },
}
local at = 4.7
step(at, function()
  local s = window()
  check("mouse: the middle button let go", s.cap & 64 == 0, s.cap)
  for _, k in ipairs(KEYS[1][2]) do key(k) end
end)
for i, k in ipairs(KEYS) do
  at = at + 0.25
  step(at, function()
    local got = typed(k[5])
    local ok = got == k[3]
    if k[4] then ok = (got .. " "):sub(1, #k[3] + 1) == k[3] .. " " end
    check("keys: " .. k[1], ok, got)
    let_go()
    local nxt = KEYS[i + 1]
    if nxt then for _, m in ipairs(nxt[2]) do key(m) end end
  end)
end
-- REAPER's shortcuts left out: Ctrl+T (Insert new track) and Space (play) typed into the window run
-- nothing; the control: Ctrl+T typed into REAPER's main window inserts a track
local st_tracks
at = at + 0.25
step(at, function()
  st_tracks = reaper.CountTracks(0)
  key('"vk":84,"ctrl":true')
end)
at = at + 0.3
step(at, function()
  local got = typed()
  let_go()
  check("keys: Ctrl+T typed into the window: the window's", got == "20/4", got)
  key('"vk":32')
end)
at = at + 0.3
step(at, function()
  local got = typed()
  check("keys: Space typed into the window: the window's", got == "32", got)
  check("keys: ... REAPER ran neither (no track inserted, not playing)", reaper.CountTracks(0) == st_tracks and reaper.GetPlayState() & 1 == 0,
        reaper.CountTracks(0) .. " tracks, play state " .. reaper.GetPlayState())
  key('"vk":84,"ctrl":true,"to_main":true')
end)
at = at + 0.3
step(at, function()
  let_go()
  check("keys: (the control) Ctrl+T typed into REAPER's window inserts a track", reaper.CountTracks(0) == st_tracks + 1, reaper.CountTracks(0))
  check("keys: ... the window got none of it", typed() == "", "")
  local s = window()
  check("keys: the focus still the window's (no menu from Alt)", s.focus == true, tostring(s.focus))
end)
-- 5. a menu over it (chunk 5: ScoreView_ShowMenu), floating then docked: at
-- the place asked for (client pixels, as gfx.x and gfx.y), an item picked with the keys (Down,
-- Down, Enter: the second) or none (Esc); "user_menu" sees the menu and types into it
local function menu_at(label, x, y)
  window('{"op":"user_menu","keys":[40,40,13]}')
  local picked = reaper.ScoreView_ShowMenu(x, y, "one|two|three")
  local s = window()
  local m = s.menu or { x = -1, y = -1 }
  check(label .. ": the menu at the place asked for (" .. x .. "," .. y .. ")", math.abs(m.x - x) <= 2 and math.abs(m.y - y) <= 2, m.x .. "," .. m.y)
  check(label .. ": Down, Down, Enter: the second item", picked == 2, picked)
  window('{"op":"user_menu"}')
  picked = reaper.ScoreView_ShowMenu(x + 40, y + 20, "one|two|three")
  check(label .. ": Esc: none", picked == 0, picked)
  check(label .. ": the focus back in the window", window().focus == true)
end
at = at + 0.2
step(at, function()
  menu_at("menu, floating", 120, 80)
  local s = window('{"op":"close"}')
  check("floating alone: closed by the script", s.open == false)
end)
at = at + 0.3
step(at, function()
  local s = window('{"op":"open","title":"Probe","dock":1,"x":200,"y":200,"w":500,"h":300}')
  check("docked alone: open, docked", s.open and s.dock & 1 == 1, s.dock)
end)
at = at + 0.5
step(at, function()
  menu_at("menu, docked", 60, 40)
  local s = window('{"op":"close"}')
  check("docked alone: closed by the script", s.open == false)
end)
end
reaper.defer(run)
