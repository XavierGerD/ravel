-- For the tests: the Score Editor in the fake REAPER, a frame at a time, as REAPER's extension runs it
-- (core/score_ffi/src/app.rs, through ScoreCore_App). A test loads it as it did the editor's script (gone
-- since 2026-12-23), then calls MOCK.deferred for each frame. Its `loop` has as upvalues
--   st   the editor's state, a copy of the core's (tests/score/editor.lua), and the score laid out, st.layout
--        and st.pages (tests/score/core.lua)
--   PV   what a test does to it besides: PV.act(name, facts) an act by its name; PV.key(c); PV.handle_mouse()
--        the mouse as gfx has it; PV.said_answer(yes); PV.RUN[name](on) what the window's side does; PV.view();
--        PV.say(text), PV.setup_open(); PV.input and PV.ask, dialogs of the tests' own (tests/ask_dialog.lua)
local C, ED, W, PT = require("score.core"), require("score.editor"), require("score.wire"), require("score.port")
local st = { layout = nil, page = true }
local PV = {}
local id, laid = 0, 0

-- the window's state for what's done between two frames: the mouse and its buttons as gfx has them
local function window()
  return { mx = gfx.mouse_x, my = gfx.mouse_y, cap = gfx.mouse_cap, wheel = gfx.mouse_wheel or 0, hwheel = gfx.mouse_hwheel or 0 }
end
-- a dialog opened since (open: there was one already) answered (MOCK.answer_dialog)
local function answered(open)
  if MOCK and MOCK.answer_dialog and st.dialog and not open then MOCK.answer_dialog(PV, st) end
end
-- the editor asked something: its answer, once what changed is taken (its state; the score laid out again),
-- what's the test's own done (PV.RUN), and a dialog opened by it answered (MOCK.answer_dialog)
local function app(op, win)
  op.id, op.win = id, win and window() or nil
  local open = st.dialog ~= nil
  local r = PT.chunk(reaper.ScoreCore_App(W.json(op)), "ScoreCore_App")
  ED.frame()
  if r.score ~= laid then
    laid, st.layout, st.pages = r.score, nil, nil
    if laid > 0 then st.layout, st.pages = C.layout() end
  end
  for _, l in ipairs(r.left or {}) do
    local f = rawget(PV.RUN, l.run) or error("the editor left something undone: " .. tostring(l.run))
    f(l.on)
  end
  answered(open)
  return r
end

function PV.act(name, facts)
  local r = app({ op = "act", act = name, facts = facts }, true)
  return r.edited, r
end
function PV.key(c) app({ op = "key", c = c }, true) end
function PV.handle_mouse() app({ op = "mouse" }, true); gfx.mouse_wheel, gfx.mouse_hwheel = 0, 0 end
function PV.said_answer(yes) app({ op = "answer", yes = yes }, true) end
function PV.view() return app({ op = "view" }) end
function PV.held() return gfx.mouse_cap & 1 == 1 end
function PV.hex(s) return (s:gsub(".", function(c) return string.format("%02x", c:byte()) end)) end
function PV.say(text) ED.say({ op = "say", text = text }) end
PV.RUN = setmetatable({}, { __index = function(_, name) return function(on) app({ op = "run", run = name, on = on }, true) end end })
function PV.setup_open() PV.RUN.setup() end
require("ask_dialog")(PV)
require("press")(ED)
local input = PV.input
function PV.input(...) input(...) answered(false) end

local function loop()
  local _, _ = st, PV                              -- (its upvalues: where the tests find them)
  if not app({ op = "frame", part = "begin" }).open then return end       -- (its window closed)
  gfx.mouse_wheel, gfx.mouse_hwheel = 0, 0
  app({ op = "frame", part = "input" })
  if app({ op = "frame", part = "end" }).draw and MOCK then MOCK.drawn[MOCK.frames] = true end
  reaper.defer(loop)
end

if MOCK then MOCK.dialog_state = function() return st.dialog end end
id = PT.chunk(reaper.ScoreCore_App(W.json({ op = "open", cmd = 55555, section = 0 })), "ScoreCore_App").id
ED.own(st, id)
reaper.atexit(function() app({ op = "close" }) end)
loop()
