-- Real-REAPER check of the mouse, the keys, the menus, the dialogs and the messages in the editor's
-- own window (docs/HOSTS.md phase 5 step 2, chunks 3 to 5), with the score view's extension loaded:
--   cd hosts/reaper/score_view; cargo build --release
--   tests/reaper_rt/run.ps1 -Driver own_mouse.lua -Plugins hosts/reaper/score_view/target/release/reaper_score_view.dll
-- (Not run since the editor is the extension's own, 2026-12-23: HAND_CHECKS.md, Windows.) The editor is run a
-- frame at a time by tests/editor.lua, so that its state can be read. It floats in its own window; the mouse is the extension's test hooks'
-- (ScoreView_Window's "user_mouse": buttons and the wheel posted to the window at a place of the
-- test's, with Ctrl or Shift as the message has them; "user_keys": REAPER's thread's keys), not the
-- real cursor. Notes clicked, Ctrl+clicked (Ctrl in the message only: let go before the frame) and
-- Shift+clicked; Ctrl+wheel over a note of a centred page that the zoom makes wider than the view:
-- the note stays under the mouse. The keys (chunk 4, "user_key": typed through REAPER's loop):
-- Up moves the selected note a step, Ctrl+Z takes it back, Ctrl+Y again, Ctrl+Alt+2 puts it in
-- voice 2, and another note after it. Chunk 5: a note's menu (a right-click, the radial menu off)
-- at the mouse, closed with Esc; a menu's item picked with the keys; a dialog in the view typed into
-- (a b c, Tab, d, Enter), another's OK clicked; the banner's message closed with Enter, its
-- question answered with Enter ("user_menu": the menu seen, keys typed into it). Then the score's menus
-- and the ribbon's, what's under the mouse, the export and what goes over the score (phase 7 step 3's
-- sixteenth to twenty-first groups). The system
-- clipboard is left alone (the user's: this REAPER shares their desktop). Writes rt_out/results.txt.
local RES = reaper.GetResourcePath()
local OUT = RES .. "/rt_out/"
local TESTS = debug.getinfo(1, "S").source:match("^@(.*[/\\])") .. "../"
reaper.RecursiveCreateDirectory(OUT, 0)
package.path = TESTS .. "?.lua;" .. package.path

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
  local f = io.open(OUT .. "done.txt", "w"); f:write("done\n"); f:close()
  reaper.Main_OnCommand(40004, 0)                            -- File: Quit REAPER
end

-- (an answer of the extension's, JSON, as a table)
local function json(text) return assert(load("return " .. text:gsub('"([%w_]+)":', "%1="):gsub("%[", "{"):gsub("%]", "}"), "=window", "t", {}))() end
local function window(op) return json(reaper.ScoreView_Window(op or '{"op":"frame"}')) end
local function mouse(m) window('{"op":"user_mouse",' .. m .. '}') end

-- the editor's state and functions: the upvalues of the loop it defers (tests/editor.lua)
local real_defer, editor = reaper.defer, nil
reaper.defer = function(f)
  if not editor then
    for i = 1, 255 do
      local n = debug.getupvalue(f, i)
      if not n then break end
      if n == "PV" then editor = f end
    end
  end
  return real_defer(f)
end
local function up(name)
  for i = 1, 255 do
    local n, v = debug.getupvalue(editor, i)
    if not n then break end
    if n == name then return v end
  end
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
  if #steps > 0 then real_defer(run) else finish() end
end

say("REAPER " .. reaper.GetAppVersion())
check("the extension is loaded (ScoreView_Window)", reaper.ScoreView_Window ~= nil)
if not reaper.ScoreView_Window then finish() return end

-- a flute's and a cello's lines of quarter notes, the tracks selected
for t, base in ipairs({ 72, 48 }) do
  reaper.InsertTrackAtIndex(t - 1, true)
  local tr = reaper.GetTrack(0, t - 1)
  reaper.GetSetMediaTrackInfo_String(tr, "P_NAME", t == 1 and "Flute" or "Cello", true)
  local item = reaper.CreateNewMIDIItemInProj(tr, 0, reaper.TimeMap2_QNToTime(0, 256), false)
  local take = reaper.GetActiveTake(item)
  for i = 0, 255 do
    reaper.MIDI_InsertNote(take, false, false, reaper.MIDI_GetPPQPosFromProjQN(take, i), reaper.MIDI_GetPPQPosFromProjQN(take, i + 1),
                           0, base + (i * 5) % 12, 90, true)
  end
  reaper.MIDI_Sort(take)
  reaper.SetTrackSelected(tr, true)
end
reaper.Undo_OnStateChange("the check's tracks")             -- (else an undo takes the project back to none)
-- (as the user's: a wide window, 4 mm staves, their zoom, the palette and the ribbon's View tab)
reaper.SetExtState("ScoreEditor", "window", os.getenv("SE_WINDOW") or "0 100 13 2354 1377", false)
reaper.SetExtState("ScoreEditor", "staff_mm", "4", false)
reaper.SetExtState("ScoreEditor", "space", "9.5589245313108", false)
reaper.SetExtState("ScoreEditor", "palette", "1", false)
reaper.SetExtState("ScoreEditor", "ribbon_tab", "view", false)
reaper.UpdateArrange()

local Q, SEL, st, PV
-- the window's inside and the mouse in it (its frame's keys and wheel left alone)
local function inside() return window('{"op":"state"}') end
local WH = dofile(debug.getinfo(1, "S").source:match("^@(.*)[\\/]") .. "/../score_where.lua")   -- (the tests': a line's staves moved)
-- a point of the score in the window (no staff hidden nor spaced here)
local function screen_of(x, y)
  local _, _, _, _, ox, oy = WH.system_rect(WH.system_of(x))
  return ox + x * st.sp, oy + y * st.sp
end
local function note_xy(si, k)
  local h = Q.notes(st.layout, { ids = true, staff = si })[k]
  local x, y = screen_of((h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2)
  return math.floor(x + 0.5), math.floor(y + 0.5)
end
local function score_tracks()                      -- (the tracks its score shows)
  local out = {}
  for i, s in ipairs(st.layout.staves) do out[i] = Q.obj_of(s.track) end
  return out
end
local function selected() return #SEL.selected(score_tracks()) end
local function click(si, k, keys)
  local x, y = note_xy(si, k)
  mouse(string.format('"x":%d,"y":%d,"button":"left","down":true%s', x, y, keys or ""))
  mouse(string.format('"button":"left","down":false%s', keys or ""))
end

step(0, function()
  dofile(TESTS .. "editor.lua")
  local s = window()
  check("the editor in its own window, floating", s.open and s.dock & 1 == 0, s.dock)
end)
step(2.5, function()
  check("the editor's state found", editor ~= nil)
  st, PV = up("st"), up("PV")
  WH.given = { st, PV }
  local tests = debug.getinfo(1, "S").source:sub(2):match("^.*[/\\]") .. "../"
  Q, SEL = dofile(tests .. "score_query.lua"), dofile(tests .. "score_sel.lua")
  check("its score laid out", st and st.layout ~= nil and #st.layout.staves == 2)
  click(1, 2)                                                -- a note: just it
end)
step(3.0, function()
  check("a click on a note selects it", selected() == 1, selected())
  click(1, 4, ',"ctrl":true')                                -- Ctrl (in the messages only): added
end)
step(3.5, function()
  check("a Ctrl+click adds the note (Ctrl let go before the frame: the click's own)", selected() == 2, selected())
  click(2, 6, ',"shift":true')                               -- Shift: the notes between
end)
-- the note of staff 1 shown nearest x (the window's inside)
local function note_near(x)
  local best, bd
  for k, h in ipairs(Q.notes(st.layout, { ids = true, staff = 1 })) do
    local nx, ny = screen_of((h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2)
    if ny > 0 and ny < inside().h and nx > 0 and nx < inside().w and (not bd or math.abs(nx - x) < bd) then best, bd = k, math.abs(nx - x) end
  end
  return best
end
step(4.0, function()
  check("a Shift+click selects the notes between", selected() > 3, selected())
  st.zoom_note = note_near(inside().w * 0.6)   -- (nearer the right edge, the scroll stops at the page's edge first)
  local x, y = note_xy(1, st.zoom_note)
  say(string.format("window %dx%d, sp %.3f, %d systems; zoom over note %d at %d,%d", inside().w, inside().h, st.sp,
                    st.pages and #st.pages.systems or -1, st.zoom_note, x, y))
  mouse(string.format('"x":%d,"y":%d', x, y))
  window('{"op":"user_keys","ctrl":true}')                   -- (the view reads Ctrl from REAPER's thread)
  st.zoom_probe = { x = x, y = y, sp = st.sp, origin = WH.origin() }
  mouse('"wheel":240,"ctrl":true')                          -- (two notches: the page, centred, then wider than the view)
end)
step(4.6, function()
  window('{"op":"user_keys","ctrl":false}')
  local p = st.zoom_probe
  local x, y = note_xy(1, st.zoom_note)
  say(string.format("zoom: sp %.3f -> %.3f; the pages' left %.1f -> %.1f; the note at %d,%d -> %d,%d (the mouse at %d,%d)",
                    p.sp, st.sp, p.origin, WH.origin(), p.x, p.y, x, y, p.x, p.y))
  check("Ctrl+wheel zooms in", st.sp > p.sp * 1.15, st.sp)
  check("... a centred page made wider than the view: the note under the mouse kept there", math.abs(x - p.x) <= 3 and math.abs(y - p.y) <= 3,
        x .. "," .. y)
  -- the wheel over the toolbar: the script's (Ctrl in the message only)
  local tx, ty = math.floor(st.layout and 200 or 200), 10
  p.sp = st.sp
  mouse(string.format('"x":%d,"y":%d,"wheel":-120,"ctrl":true', tx, ty))
end)
-- the keys: the flute's pitches added up, REAPER's last undo point
local function key(k) window('{"op":"user_key",' .. k .. '}') end
local function let_go() window('{"op":"user_keys","ctrl":false,"shift":false,"alt":false}') end
local function pitches()
  local tr = reaper.GetTrack(0, 0)
  if not tr then return -1 end
  local take = reaper.GetActiveTake(reaper.GetTrackMediaItem(tr, 0))
  local sum, i = 0, 0
  while true do
    local ok, _, _, _, _, _, pitch = reaper.MIDI_GetNote(take, i)
    if not ok then break end
    sum, i = sum + pitch, i + 1
  end
  return sum
end
local function last_undo() return reaper.Undo_CanUndo2(0) or "" end
local function voice2()                                      -- (the flute's notes in voice 2: on channel 2)
  local take = reaper.GetActiveTake(reaper.GetTrackMediaItem(reaper.GetTrack(0, 0), 0))
  local n, i = 0, 0
  while true do
    local ok, _, _, _, _, chan = reaper.MIDI_GetNote(take, i)
    if not ok then break end
    if chan == 1 then n = n + 1 end
    i = i + 1
  end
  return n
end
step(5.2, function()
  local p = st.zoom_probe
  say(string.format("zoom over the toolbar: sp %.3f -> %.3f", p.sp, st.sp))
  click(1, st.zoom_note)                                     -- a note: just it
end)
step(5.6, function()
  check("keys: a note selected", selected() == 1, selected())
  st.key_probe = pitches()
  key('"vk":38')                                             -- Up: a step up
end)
step(6.0, function()
  check("keys: Up moves the note (the flute's pitches)", pitches() ~= st.key_probe, pitches() - st.key_probe)
  st.key_up = pitches()
  key('"vk":90,"ctrl":true')                                 -- Ctrl+Z
end)
step(6.4, function()
  let_go()
  check("keys: Ctrl+Z takes it back", pitches() == st.key_probe, pitches() - st.key_probe)
  key('"vk":89,"ctrl":true')                                 -- Ctrl+Y
end)
step(6.8, function()
  let_go()
  check("keys: Ctrl+Y does it again", pitches() == st.key_up, pitches() - st.key_probe)
  st.voice_probe = voice2()
  key('"vk":50,"ctrl":true,"alt":true')                      -- Ctrl+Alt+2: voice 2
end)
step(7.2, function()
  let_go()
  check("keys: Ctrl+Alt+2: voice 2", last_undo():find("voice 2") ~= nil and voice2() == st.voice_probe + 1, last_undo() .. ", " .. voice2())
  click(1, st.zoom_note + 2)
end)
step(7.6, function()
  key('"vk":50,"ctrl":true,"alt":true')                      -- again, on another note
end)
step(8.0, function()
  let_go()
  check("keys: Ctrl+Alt+2 again, another note: voice 2 too (each press its own)", voice2() == st.voice_probe + 2, voice2())
  check("keys: REAPER's own shortcuts left out (no track inserted by any)", reaper.CountTracks(0) == 2, reaper.CountTracks(0))
  -- a note's menu: a right-click (the radial menu off), Esc
  st.radial_menu = false
  st.menu_undo = last_undo()
  window('{"op":"user_menu"}')
  local x, y = note_xy(1, st.zoom_note + 4)
  st.menu_probe = { x = x, y = y }
  mouse(string.format('"x":%d,"y":%d,"button":"right","down":true', x, y))
  mouse('"button":"right","down":false')
end)
step(8.5, function()
  local m, p = window().menu or { x = -1, y = -1 }, st.menu_probe
  check("menus: a note's menu at the mouse (" .. p.x .. "," .. p.y .. ")", math.abs(m.x - p.x) <= 3 and math.abs(m.y - p.y) <= 3, m.x .. "," .. m.y)
  check("menus: ... Esc: nothing done", last_undo() == st.menu_undo, last_undo())
  -- a menu's item picked with the keys (Down, Down, Enter: the second)
  window('{"op":"user_menu","keys":[40,40,13]}')
  local picked = reaper.ScoreView_ShowMenu(300, 200, "one|two|three")
  m = window().menu or { x = -1, y = -1 }
  check("menus: one shown at 300, 200: the second item", picked == 2 and m.x == 300 and m.y == 200,
        picked .. " at " .. m.x .. "," .. m.y)
  -- a dialog in the view: typed into (its value selected: replaced), Tab, the next field, Enter
  st.dialog_got = nil
  PV.input("Probe", { { "Value", "4/4" }, { "Other", "x" } }, function(v) st.dialog_got = v[1] .. "|" .. v[2] end)
  key('"char":"a"'); key('"char":"b"'); key('"char":"c"')
end)
-- (a key with a code, Tab, posted after characters would come before them: their characters are
-- made as REAPER handles the keys, after what was posted with them; typed, each comes in turn)
step(8.9, function()
  key('"vk":9'); key('"char":"d"')
end)
step(9.2, function()
  key('"vk":13')
end)
step(9.5, function()
  check("dialogs: typed into (a b c, Tab, d), Enter: its values", st.dialog_got == "abc|d" and st.dialog == nil,
        tostring(st.dialog_got) .. ", " .. tostring(st.dialog ~= nil))
  st.dialog_got = nil
  PV.input("Probe", { { "Value", "4/4" } }, function(v) st.dialog_got = v[1] end)
  key('"char":"q"')
end)
step(9.9, function()
  local ok_hit
  for _, h in ipairs(st.dialog and st.dialog.hits or {}) do if h.id == "ok" then ok_hit = h end end
  check("dialogs: drawn, its OK button found", ok_hit ~= nil)
  if ok_hit then
    mouse(string.format('"x":%d,"y":%d,"button":"left","down":true', math.floor(ok_hit.x + ok_hit.w / 2), math.floor(ok_hit.y + ok_hit.h / 2)))
    mouse('"button":"left","down":false')
  end
end)
step(10.3, function()
  check("dialogs: ... its OK clicked: its value", st.dialog_got == "q" and st.dialog == nil, tostring(st.dialog_got))
  PV.say("A message from the check")
end)
step(10.6, function()
  check("messages: the banner's message shown", (st.said and st.said.text) == "A message from the check", tostring((st.said and st.said.text)))
  key('"vk":13')
end)
step(11.0, function()
  check("messages: ... closed with Enter", st.said == nil, tostring((st.said and st.said.text)))
  st.asked = nil
  PV.ask("A question from the check?", "Do it", function() st.asked = true end)
  key('"vk":13')
end)
step(11.4, function()
  check("messages: a question answered yes with Enter", st.asked == true and st.said == nil, tostring(st.asked))
  click(1, st.zoom_note + 2)
end)
-- the score's menus done by the core (score_menus.rs): K's, picked with the keys; the radial one, its
-- choice let go on
step(11.8, function()
  st.markers = reaper.CountTempoTimeSigMarkers(0)
  window('{"op":"user_menu","keys":[40,40,13]}')
  key('"char":"k"')
end)
step(12.3, function()
  let_go()
  local ok = last_undo():find("time signature 3/4", 1, true) ~= nil and reaper.CountTempoTimeSigMarkers(0) > st.markers
  check("menus: K on a note, the second time signature picked: 3/4 from its bar, one step", ok, last_undo() .. ", " .. reaper.CountTempoTimeSigMarkers(0))
  st.radial_menu = true
  local x, y = note_xy(1, st.zoom_note + 3)
  mouse(string.format('"x":%d,"y":%d,"button":"right","down":true', x, y))
end)
-- where a radial menu's choice is, from the core's menu (radial_view.rs's op "menu")
local function radial_at(group, choice)
  local r = require("score.editor").radial({ op = "menu" })
  for _, g in ipairs(r.pages and r.pages[1] or {}) do
    if g.id == group then
      local a, radius = g.angle, (r.inner + r.middle) / 2
      if choice then
        radius = (r.middle + r.outer) / 2
        for _, e in ipairs(g.children) do if e.id == choice then a = e.angle end end
      end
      return math.floor(r.x + radius * math.cos(a) + 0.5), math.floor(r.y + radius * math.sin(a) + 0.5)
    end
  end
end
step(12.7, function()
  check("the radial menu opened where a note is right-clicked", st.radial ~= nil)
  local x, y = radial_at("Dynamic")
  if x then mouse(string.format('"x":%d,"y":%d', x, y)) end
end)
step(13.0, function()
  local x, y = radial_at("Dynamic", "pp")
  if x then mouse(string.format('"x":%d,"y":%d', x, y)) end
end)
step(13.3, function() mouse('"button":"right","down":false') end)
step(13.7, function()
  check("...let go on Dynamic, pp: done, the menu closed", st.radial == nil and last_undo():find("dynamic pp", 1, true) ~= nil, last_undo())
end)
-- the ribbon's buttons and menus done by the core (tab_menus.rs): a tab, a button, a button's own menu and
-- another tab's, picked with the keys
local function press(id, button)
  for _, b in ipairs(require("score.editor").ribbon({ op = "frame", mx = inside().mx, my = inside().my, view = PV.view() }).boxes) do
    if b.id == id then
      mouse(string.format('"x":%d,"y":%d,"button":"%s","down":true', math.floor(b.x + b.w / 2), math.floor(b.y + b.h / 2), button or "left"))
      mouse(string.format('"button":"%s","down":false', button or "left"))
      return b
    end
  end
  check("the ribbon has a button " .. id, false)
end
local function kept(k) return select(2, reaper.GetProjExtState(0, "ScoreEditor", k)) end
step(14.0, function() press("tab:score") end)
step(14.4, function()
  check("the ribbon: its Score tab clicked, shown", st.ribbon_tab == "score", st.ribbon_tab)
  press("transposed")
end)
step(14.8, function()
  check("...Transposed clicked: kept with the project", kept("written") == "1", kept("written"))
  window('{"op":"user_menu","keys":[40,40,40,13]}')
  st.under = press("bar_numbers")
end)
step(15.3, function()
  local m, b = window().menu or { x = -1, y = -1 }, st.under or { x = 0, y = 0, h = 0 }
  check("...Bar numbers' own menu just under it, the third picked: hidden", kept("bar_numbers") == "none" and math.abs(m.x - b.x) <= 3 and math.abs(m.y - b.y - b.h) <= 3,
        kept("bar_numbers") .. ", " .. m.x .. "," .. m.y .. " for " .. b.x .. "," .. b.y + b.h)
  st.was = st.palette
  window('{"op":"user_menu","keys":[40,40,13]}')
  press("tab:view", "right")
end)
step(15.8, function()
  check("...the View tab right-clicked, Show note palette picked: turned and saved, the Score tab still shown",
        st.palette == not st.was and reaper.GetExtState("ScoreEditor", "palette") == (st.was and "0" or "1") and st.ribbon_tab == "score",
        tostring(st.palette) .. " " .. reaper.GetExtState("ScoreEditor", "palette") .. " " .. tostring(st.ribbon_tab))
  press("t_play")
end)
-- what the core draws over the lines now in a colour ("r g b a"): each rect's or glyph's place in the window
local function above()
  local op = { id = require("score.editor").id(), how = "lines", native = true, mx = inside().mx, my = inside().my, view = PV.view() }
  return load(assert(reaper.ScoreCore_Overlays(require("score.wire").json(op)), reaper.ScoreCore_Error()))()
end
local function over(colour)
  local out, k = {}, st.sp / st.pages.space
  for _, l in ipairs(above().lines) do
    local c
    for o in l.text:gmatch("[^\n]+") do
      c = o:match("^C (.*)") or c
      local x, y, w, h = o:match("^R (%S+) (%S+) (%S+) (%S+)")
      if not x then x, y = o:match("^E %S+ %S+ 0 0 (%S+) (%S+)") end
      if x and c == colour then out[#out + 1] = { x = l.x + x * k, y = l.y + y * k, w = (w or 0) * k, h = (h or 0) * k } end
    end
  end
  return out
end
step(16.3, function()
  check("...the transport's play: REAPER plays", reaper.GetPlayState() & 1 == 1, reaper.GetPlayState())
  local c, tick = over("0.569 0.518 0.851 0.950"), reaper.TimeMap2_timeToQN(0, reaper.GetPlayPosition()) * 960
  local x = screen_of(Q.x_at(st.layout, tick), 0)
  check("...the play cursor drawn where it plays", tick > 0 and #c == 1 and math.abs(c[1].x - x) <= 3, #c .. ": " .. tostring(c[1] and c[1].x) .. " for " .. x)
  press("t_stop")
end)
step(16.8, function()
  check("...stop: stopped", reaper.GetPlayState() == 0, reaper.GetPlayState())
  local tick = reaper.TimeMap2_timeToQN(0, reaper.GetCursorPosition()) * 960
  local e, x = over("0.500 0.500 0.500 0.800"), screen_of(Q.x_at(st.layout, tick), 0)
  check("...the edit cursor alone drawn, where it is", #over("0.569 0.518 0.851 0.950") == 0 and #e == 1 and math.abs(e[1].x - x) <= 1.5,
        #e .. ": " .. tostring(e[1] and e[1].x) .. " for " .. x)
end)
-- what's under the mouse found by the core (under.rs): a barline, a bar, a staff's name, and a note of a
-- staff moved down by hand, where its line draws it
local function shown(x, y) return x > 200 and x < inside().w - 60 and y > 160 and y < inside().h - 60 end
-- the first place in the window of(measure, staff, how far up its line draws the staff) gives: x, y, bar, staff
local function place(of)
  for i, m in ipairs(st.layout.measures) do
    local sy = WH.system_of(m.x + m.w / 2)
    local fold = WH.line_fold(sy, st.layout)
    local _, _, _, _, ox, oy = WH.system_rect(sy)
    for k, s in ipairs(st.layout.staves) do
      local x, y = of(m, s, i, k)
      if x then
        x, y = math.floor(ox + x * st.sp + 0.5), math.floor(oy + (y - (fold and fold.dy[k] or 0)) * st.sp + 0.5)
        if shown(x, y) then return x, y, i - 1, k end
      end
    end
  end
end
local function press_at(x, y, button)
  mouse(string.format('"x":%d,"y":%d,"button":"%s","down":true', x or 0, y or 0, button or "left"))
  mouse(string.format('"button":"%s","down":false', button or "left"))
end
step(17.2, function()
  local x, y, bar, k = place(function(m, s) return m.x + m.w, s.top + 1 end)
  st.want = { bar, k }
  press_at(x, y)
end)
step(17.6, function()
  local b = st.sel_barline
  check("a barline clicked: selected", b and b.m == st.want[1] and b.staff == st.want[2], b and b.m .. "/" .. b.staff)
  local x, y, bar, k = place(function(m, s, _, k) if k == 2 then return m.x + m.w - 1.2, s.top - 0.8 end end)
  st.want = { bar, k }
  press_at(x, y)
end)
step(18.0, function()
  local r = st.sel_bars and require("score.editor").bars({ op = "range" }).range or {}
  local seen = table.concat({ r.s1 or "-", r.s2 or "-", r.m1 or "-", r.m2 or "-" }, " ")
  check("a bar clicked between its notes: selected, the barline let go",
        seen == table.concat({ 2, 2, st.want[1], st.want[1] }, " ") and st.sel_barline == nil, seen)
  local sy = WH.system_of(st.layout.measures[st.want[1] + 1].x)
  local bx, _, _, _, _, oy = WH.system_rect(sy)
  window('{"op":"user_menu","keys":[27]}')
  st.under = { x = math.floor(bx + 1.5 * st.sp), y = math.floor(oy + (st.layout.staves[2].top + 2) * st.sp) }
  press_at(st.under.x, st.under.y, "right")
end)
step(18.5, function()
  local m = window().menu or {}
  check("a staff's name right-clicked: its menu there", m.x and math.abs(m.x - st.under.x) <= 3 and math.abs(m.y - st.under.y) <= 3 and st.sel_bars ~= nil,
        tostring(m.x) .. "," .. tostring(m.y) .. " for " .. st.under.x .. "," .. st.under.y)
  local g, id = {}, reaper.GetTrackGUID(Q.obj_of(st.layout.staves[2].track)) .. ":0"
  for i, sy in ipairs(st.pages.systems) do g[i] = (sy.m1 - 1) .. ":" .. id .. "=6;" end
  reaper.SetProjExtState(0, "ScoreEditor", "line_gaps", table.concat(g))
  reaper.ScoreCore_EditorFrame(string.format('{"id":%d,"op":"edited"}', require("score.editor").id()))   -- (read again)
end)
step(19.0, function()
  local hits = Q.notes(st.layout, { ids = true, staff = 2 })
  local x, y = place(function(m, _, _, k)
    if k ~= 2 then return end
    for _, h in ipairs(hits) do if h.x1 >= m.x and h.x2 < m.x + m.w then st.want = h; return (h.x1 + h.x2) / 2, (h.y1 + h.y2) / 2 end end
  end)
  st.moved = st.pages.systems[1].bands ~= nil
  press_at(x, y)
end)
step(19.5, function()
  local n = SEL.selected(score_tracks())
  local h; for _, x in ipairs(Q.notes(st.layout, { ids = true, staff = 2 })) do if x.note.sel then h = x end end
  check("a note of a staff moved down by hand, clicked where its line draws it: selected", st.moved and #n == 1 and h and h.ev.tick == st.want.ev.tick,
        tostring(st.moved) .. " " .. #n .. " " .. tostring(h and h.ev.tick) .. " for " .. st.want.ev.tick)
  -- the pages exported by the core (export.rs): REAPER's dialog answered here, not shown
  st.asks = reaper.GetUserInputs
  reaper.GetUserInputs = function(title, n, captions, defaults) st.asked = { title, n, captions, defaults }; return true, OUT .. "Été|svg" end
  press("export")
end)
step(20.0, function()
  reaper.GetUserInputs = st.asks
  local q = st.asked or {}
  local pages, i = 0, 0
  while true do
    local name = reaper.EnumerateFiles(OUT, i)
    if not name then break end
    if name:find("^Été.*%.svg$") then pages = pages + 1 end
    i = i + 1
  end
  check("Export clicked: REAPER's dialog asked for, in the project's folder", q[1] == "Export the score" and q[2] == 2 and q[4] == reaper.GetProjectPath("") .. "/Score|svg", q[4])
  check("...the pages written as SVG, a name with accents, said", pages == st.pages.count and (st.notice or {}).text == (pages == 1 and "Exported: " .. OUT .. "Été.svg"
        or "Exported: " .. pages .. " SVG files: " .. OUT .. "Été-1.svg ..."), pages .. " of " .. st.pages.count .. ", " .. tostring((st.notice or {}).text))
  -- note input on the staff moved down: the note a click would enter, under the mouse
  st.at = { place(function(m, s, _, k) if k == 2 then return m.x + m.w * 0.6, s.top + 2 end end) }
  st.input, st.caret = true, 0
  mouse(string.format('"x":%d,"y":%d', st.at[1] or 0, st.at[2] or 0))
end)
step(20.5, function()
  local g, hint = nil, above().hint               -- (recorded for each of the line's bands, cut to it: its staff's)
  for _, o in ipairs(over("0.588 0.541 0.878 0.750")) do if not g or math.abs(o.y - st.at[2]) < math.abs(g.y - st.at[2]) then g = o end end
  check("note input: the note a click would enter drawn at the mouse, its name said", g and hint and math.abs(g.y - st.at[2]) <= st.sp * 0.3
        and math.abs(g.x - st.at[1]) <= 8 * st.sp, tostring(hint) .. " " .. tostring(g and g.x) .. "," .. tostring(g and g.y) .. " for " .. tostring(st.at[1]) .. "," .. tostring(st.at[2]))
  st.input = false
  -- a slur on the staff moved down: selected, its start pulled up with the mouse
  require("score.editor").bars({ op = "select", staff = 2, bar = 0, extend = false })
  PV.act("slur", {})
end)
-- the selected slur's start as its line draws it, in the window
local function slur_start()
  local m = st.sel_mark
  if not (m and m.curve) then return 0, 0 end
  local x, y = m.curve.pts[1], m.curve.pts[2]
  local sy = WH.system_of(x)
  local fold = WH.line_fold(sy, st.layout)
  local _, _, _, _, ox, oy = WH.system_rect(sy)
  return ox + x * st.sp, oy + (y - (fold and fold.dy[m.staff] or 0)) * st.sp
end
-- whether a handle's square is drawn at (x, y): where the nearest is
local function square_at(x, y)
  local d, at = math.huge, "none"
  for _, r in ipairs(over("0.475 0.424 0.749 1.000")) do
    local cx, cy = r.x + r.w / 2, r.y + r.h / 2
    if math.abs(cx - x) + math.abs(cy - y) < d then d, at = math.abs(cx - x) + math.abs(cy - y), string.format("%.1f,%.1f", cx, cy) end
  end
  return d <= 2.5, at .. string.format(" for %.1f,%.1f", x, y)
end
step(21.0, function()
  for _, m in ipairs(Q.marks(st.layout, { kinds = { slur = true } })) do if m.staff == 2 then st.sel_mark = m end end
  local x, y = slur_start()
  st.at = { x, y }
  local ok, where = square_at(x, y)
  check("a slur on the staff moved down, selected: its start's handle drawn there", st.sel_mark ~= nil and ok, where)
  mouse(string.format('"x":%d,"y":%d,"button":"left","down":true', math.floor(x + 0.5), math.floor(y + 0.5)))
end)
step(21.3, function() mouse(string.format('"x":%d,"y":%d', math.floor(st.at[1] + 0.5), math.floor(st.at[2] - 3 * st.sp + 0.5))) end)
step(21.7, function()
  local ok, where = square_at(st.at[1], st.at[2] - 3 * st.sp)
  check("...pulled up 3 spaces, the button held: the handle under the mouse", (st.mouse_down or {}).kind == "slur_pin" and ok, where)
  mouse('"button":"left","down":false')
end)
step(22.2, function()
  local x, y = slur_start()
  local ok, where = square_at(x, y)
  check("...let go: the slur kept so, its handle still there", ok and math.abs(y - (st.at[2] - 3 * st.sp)) <= 2.5 and last_undo():lower():find("slur") ~= nil, where .. " " .. last_undo())
  press("tab:layout")                                        -- (the zoom buttons are there)
end)
-- the zoom's button; the last line, out of view, brought into it as REAPER plays there; the wheel turned
-- meanwhile: the view left where it was turned to, then brought back (scroll.rs)
step(22.6, function()
  st.was = st.sp
  press("zoom_in")
end)
step(23.0, function()
  check("the ribbon's zoom button: zoomed in by 1.15", math.abs(st.sp / st.was - 1.15) < 1e-9, st.sp / st.was)
  st.last = st.pages.systems[#st.pages.systems]
  reaper.SetEditCurPos(reaper.TimeMap2_beatsToTime(0, 0, st.last.m1 - 1), false, false)
  st.follow, st.scroll_x, st.scroll_y = true, 0, 0
  local _, y, _, h = WH.system_rect(st.last)
  st.out = y + h > inside().h
  press("t_play")
end)
local function last_in_view()
  local _, y, _, h = WH.system_rect(st.last)
  return y >= 94 and y + h <= inside().h, string.format("%.0f to %.0f of %d, scroll %.0f,%.0f", y, y + h, inside().h, st.scroll_x, st.scroll_y)
end
step(23.7, function()
  local ok, where = last_in_view()
  check("playing on the last line, out of view: brought into view", st.out and ok and reaper.GetPlayState() & 1 == 1, where)
  st.at = st.scroll_y
  mouse(string.format('"x":%d,"y":%d', math.floor(inside().w / 2), math.floor(inside().h / 2)))
  mouse('"wheel":960')
end)
step(23.9, function()
  local ok, where = last_in_view()
  check("...the wheel turned up: the view goes there, not pulled back at once", st.scroll_y < st.at - 50 and not ok, where)
end)
step(24.7, function()
  local ok, where = last_in_view()
  check("...a moment later the line playing is in view again", ok and reaper.GetPlayState() & 1 == 1, where)
  press("t_stop")
end)
step(25.1, function()
  mouse('"free":true')
  window('{"op":"user_close"}')
end)
real_defer(run)
