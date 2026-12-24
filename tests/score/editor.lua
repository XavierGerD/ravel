-- The editor's state, owned by the core (core/score_core/src/editor.rs), as the tests read and change it
-- (tests/editor.lua's `st`; it was the editor's script's): a copy of the core's, taken again when the core
-- changed any of it (ED.frame), its fields written through (ScoreCore_EditorSet).
--   ED.own(st, id): st made to read and write the state of editor `id`, what st has of its FIELDS given
--     to it. ED.frame(): the core's changes taken (once a frame, and after a call that may
--     have made some: a key, keys.rs). ED.bars(op): the bar selection (sel_bars.rs) asked or changed.
-- st.sel_bars (the bar selection, Sibelius's passage: { a = { key, bar }, b = { key, bar } }, its
-- anchor and end) is the core's too: read from the copy; written nil it ends, written
-- { a = { staff, bar }, b = { staff, bar } } (staves by their place in the layout) it's set.
-- st.sel_mark (the marking selected: sel_mark.rs) is the layout's record (st.layout's) of the
-- place the core keeps; written a record of the layout's (its i) it's selected, nil none
-- (found again by the core's rebuild after the score is laid out again). st.sel_piece ({ tick }: one
-- piece of a tied note selected on its own) is the core's piece_tick. st.dialog (the dialog in the
-- view: view_dialog.rs) is the core's, read only (ED.dialog: opened, typed into, closed there).
-- st.said ({ text, yes, buttons }: the banner's message), st.notice ({ text }) and st.message (what
-- the editor says: messages.rs) are the core's: st.message written through; st.said and st.notice
-- written nil let go (no answer), else said through ED.say (PV.say, notice). st.setup
-- (Instrument Setup's and MIDI Setup's view: setup_view.rs) is the core's, read only. st.rubato
-- ({ q1, q2, at, count }: a recording going on) and
-- st.rubato_result ({ q1, q2, text }: its result shown) are the core's (rubato_view.rs): written nil,
-- the recording let go, the result kept (its banner gone). The other selections
-- (sel_other.rs: what one selected lets go of decided there) are the core's: st.sel_marks (the
-- layout's records of a box's markings, found again after a rebuild), st.sel_break (a break's mark:
-- its bar), st.sel_barline ({ m, staff }), st.dyn_span ({ track, staff, t1, t2, voice, y,
-- owner_part }: a span in a dynamics row) and st.anchor ({ staff, tick }), written through (nil:
-- none). st.radial ({ page, group, hover, x, y, scale, inner, middle, outer, moved }: the radial
-- note menu open, radial_view.rs) is the core's, read only. st.ribbon_tab (the ribbon's tab
-- shown: ribbon_view.rs, the user's setting) is the core's, written through (and saved).
-- st.mouse_down (the mouse's press, its plain facts: press_view.rs) is the core's, read only.
-- right_down, dialog_held, drag_steps and drag_fifths are FIELDS. st.focus (true: Focus on staves
-- on; the staves it keeps, and what's shown when, the core's: shown.rs) is turned by its act (focus);
-- written nil, off.
local ED = {}

-- the fields the core owns, as score_core's editor.rs names them (a number, a boolean, or a number
-- or none)
ED.FIELDS = {
  "scroll_x", "scroll_y", "sp",
  "follow", "palette", "radial_menu", "spacing", "default_staff_gap", "default_group_gap",
  "show_diff", "page", "staff_mm",
  "input", "caret", "caret_staff", "dur", "dots", "last_pitch", "tuplet", "voice", "grace_next",
  "piece_tick", "reselect",
  "right_down", "dialog_held", "drag_steps", "drag_fifths",
}
local owned = {}
for _, k in ipairs(ED.FIELDS) do owned[k] = true end
local W = require("score.wire")

local copy, version, id = nil, nil, 0
local piece                                           -- (st.sel_piece: one table while its tick stays)   -- (id: this editor's state's in the core, which keeps one an editor)

-- a field written to the core: the value it keeps (a boolean given none: false)
local function set(k, v)
  local kind = type(v) == "number" and 1 or type(v) == "boolean" and 2 or v == nil and 0 or -1
  local r = kind >= 0 and reaper.ScoreCore_EditorSet(k, kind == 2 and (v and 1 or 0) or (v or 0), kind, id) or 0
  if r == 2 then return false end
  if r ~= 1 then
    error("editor: st." .. k .. " = " .. tostring(v) .. ": " .. tostring(reaper.ScoreCore_Error and reaper.ScoreCore_Error()), 3)
  end
  return v
end

-- the other selections (sel_other.rs): a box's markings (their places), a break's mark (its bar),
-- a barline ({ m, staff }), a span in a dynamics row ({ staff, t1, t2, voice, y }), Shift+click's
-- anchor ({ staff, tick })
local OTHERS = { "sel_marks", "sel_break", "sel_barline", "dyn_span", "anchor" }
local other = {}
for _, k in ipairs(OTHERS) do other[k] = true end
local marks_read, span_read = {}, {}                   -- (the records read: the same while unchanged)

-- the core's state taken into the copy
local function take()
  local state = assert(load(assert(reaper.ScoreCore_EditorState(), "editor: no state")))()
  for _, k in ipairs(ED.FIELDS) do copy[k] = state[k] end
  copy.sel_mark = state.sel_mark                      -- (its place among the layout's marks)
  copy.dialog = state.dialog
  copy.said, copy.notice, copy.message = state.said, state.notice, state.message
  copy.setup = state.setup
  copy.radial = state.radial
  copy.ribbon_tab = state.ribbon_tab
  copy.mouse_down = state.press
  copy.focus = state.focus
  copy.drag = state.drag
  copy.rubato, copy.rubato_result = state.rubato, state.rubato_result
  for _, k in ipairs(OTHERS) do copy[k] = state[k] end
  local b, old = state.sel_bars, copy.sel_bars        -- (the same passage: the same table, a frame's key)
  if not (b and old and b.a.key == old.a.key and b.a.bar == old.a.bar and b.b.key == old.b.key and b.b.bar == old.b.bar) then
    copy.sel_bars = b
  end
end

-- a core call of op (JSON) on this editor: its answer
local function call(fn, op)
  op.id = id
  local text = reaper[fn](W.json(op))
  if not text then error("editor: " .. fn .. " " .. tostring(op.op or op.act) .. ": " .. tostring(reaper.ScoreCore_Error and reaper.ScoreCore_Error()), 3) end
  return assert(load(text))()
end

-- what the editor says (messages.rs's ops: say, answer, notice, clear_notice, message, and the tests'
-- buttons): its answer, a change taken
function ED.say(op)
  local r = call("ScoreCore_EditorSay", op)
  ED.frame()
  return r
end

-- a frame's work (frame.rs's ops: open, begin, end, look, edited, close): its answer, a change taken
function ED.tick(op)
  local r = call("ScoreCore_EditorFrame", op)
  ED.frame()
  return r
end

-- an action done whole by the core (actions.rs: act and its facts): its answer ({ edited }: the
-- score to be read again), a change taken
function ED.act(op)
  local r = call("ScoreCore_EditorAct", op)
  ED.frame()
  return r
end

-- the ribbon toolbar (ribbon_view.rs's ops: tab, the tests' frame): its answer, a change taken
function ED.ribbon(op)
  local r = call("ScoreCore_EditorRibbon", op)
  ED.frame()
  return r
end

-- the radial note menu open (radial_view.rs's ops: close, and the tests' menu; the act
-- note_radial opens it): its answer, a change taken
function ED.radial(op)
  local r = call("ScoreCore_EditorRadial", op)
  ED.frame()
  return r
end

-- the other selections changed (sel_other.rs's ops: marks, break, barline, dyn_span, anchor), a change
-- taken
function ED.sel(op)
  local r = call("ScoreCore_EditorSel", op)
  ED.frame()
  return r
end

-- one of them written (st.sel_marks = the layout's records, st.sel_break = a bar, st.sel_barline =
-- { m, staff }, st.dyn_span = { staff, t1, t2, voice, y }, st.anchor = { staff, tick }; nil: none)
local function write_other(k, v)
  if v == nil and copy[k] == nil then return end
  if k == "sel_marks" then
    local is = {}
    for n, m in ipairs(v or {}) do
      if not m.i then error("editor: st.sel_marks[" .. n .. "] isn't one of the layout's markings", 3) end
      is[n] = m.i
    end
    return ED.sel({ op = "marks", is = is })
  elseif k == "sel_break" then
    if v == copy.sel_break then return end
    return ED.sel({ op = "break", bar = v })
  elseif k == "sel_barline" then
    return ED.sel({ op = "barline", m = v and v.m, staff = v and v.staff })
  elseif k == "dyn_span" then
    return ED.sel({ op = "dyn_span", staff = v and v.staff, t1 = v and v.t1, t2 = v and v.t2, voice = v and v.voice, y = v and v.y })
  elseif k == "anchor" then
    return ED.sel({ op = "anchor", staff = v and v.staff, tick = v and v.tick })
  end
end

-- one of them read: a box's markings as the layout's records, a span with its staff's track
local function read_other(t, k)
  local v, lay = copy[k], rawget(t, "layout")
  if v == nil then return nil end
  if k == "sel_marks" then
    if not lay then return nil end
    if marks_read.v ~= v or marks_read.lay ~= lay then
      marks_read = { v = v, lay = lay, list = require("score.core").marks(lay, v) }
    end
    return marks_read.list
  elseif k == "dyn_span" then
    if span_read.v ~= v or span_read.lay ~= lay then
      local s = lay and lay.staves[v.staff]
      span_read = { v = v, lay = lay, span = { track = s and s.track, owner_part = s and s.grand_part, staff = v.staff,
                                                t1 = v.t1, t2 = v.t2, voice = v.voice, y = v.y } }
    end
    return span_read.span
  end
  return v
end

-- recorded rubato as shown (rubato_view.rs's ops: keep, drop): its answer, a change taken
function ED.rubato(op)
  local r = call("ScoreCore_EditorRubato", op)
  ED.frame()
  return r
end

-- Instrument Setup's and MIDI Setup's view (setup_view.rs's ops): its answer, a change taken
function ED.setup(op)
  local r = call("ScoreCore_EditorSetup", op)
  ED.frame()
  return r
end

-- the dialog in the view asked of the core, or changed there (view_dialog.rs's ops): its answer, a
-- change taken
function ED.dialog(op)
  local r = call("ScoreCore_EditorDialog", op)
  ED.frame()
  return r
end

-- the bar selection asked of the core, or changed there (op: range; select = staff, bar, extend;
-- set = a, b = { staff, bar }; bars = m1, m2; clear): its
-- answer, { range = { s1, s2, m1, m2, t1, t2 } (none: no passage) }; a change taken
function ED.bars(op)
  local r = call("ScoreCore_EditorBars", op)
  if op.op ~= "range" then ED.frame() end
  return r
end

function ED.own(st, editor)
  id = editor
  copy = {}
  for _, k in ipairs(ED.FIELDS) do                    -- (what the script decides itself given to the core)
    local v = rawget(st, k)
    rawset(st, k, nil)
    if v ~= nil then set(k, v) end
  end
  for _, k in ipairs({ "sel_bars", "sel_mark", "sel_piece", "dialog", "said", "notice", "message", "setup", "rubato", "rubato_result", "radial", "ribbon_tab", "mouse_down", "focus", "drag" }) do rawset(st, k, nil) end
  for _, k in ipairs(OTHERS) do rawset(st, k, nil) end
  take()
  version = reaper.ScoreCore_EditorVersion(id)
  return setmetatable(st, {
    __index = function(t, k)
      if k == "sel_mark" then
        local i, lay = copy.sel_mark, rawget(t, "layout")
        return i and lay and require("score.core").marks(lay, { i })[1] or nil
      elseif k == "sel_piece" then
        local tick = copy.piece_tick
        if tick == nil then return nil end
        if not (piece and piece.tick == tick) then piece = { tick = tick } end
        return piece
      elseif other[k] then return read_other(t, k)
      end
      return copy[k]
    end,
    __newindex = function(t, k, v)
      if k == "sel_mark" then
        if v == nil and copy.sel_mark == nil then return end
        if v ~= nil and not v.i then error("editor: st.sel_mark set to what isn't one of the layout's markings", 2) end
        call("ScoreCore_EditorMark", { op = "set", i = v and v.i or nil })
        return ED.frame()
      elseif k == "said" or k == "notice" then
        if v ~= nil then error("editor: st." .. k .. " is said through the core: PV.say, notice", 2) end
        if copy[k] == nil then return end
        ED.say({ op = k == "said" and "answer" or "clear_notice", yes = false })
        return
      elseif k == "message" then
        if v ~= nil and type(v) ~= "string" then error("editor: st.message is text", 2) end
        if copy.message ~= v then ED.say({ op = "message", text = v }) end
        return
      elseif k == "dialog" then
        error("editor: st.dialog is the core's: the act that asks opens it, ED.dialog closes it", 2)
      elseif other[k] then return write_other(k, v)
      elseif k == "rubato" or k == "rubato_result" then
        if v ~= nil then error("editor: st." .. k .. " is the core's: recorded there (live.rs)", 2) end
        if copy[k] ~= nil then ED.rubato({ op = k == "rubato" and "drop" or "keep" }) end
        return
      elseif k == "ribbon_tab" then
        if type(v) ~= "string" then error("editor: st.ribbon_tab is a tab's id", 2) end
        if copy.ribbon_tab ~= v then ED.ribbon({ op = "tab", tab = v }) end
        return
      elseif k == "mouse_down" then
        error("editor: st.mouse_down is the core's: its mouse's press (ED.mouse)", 2)
      elseif k == "drag" then
        error("editor: st.drag is the core's: the press's drag lays it out, the release lets it go", 2)
      elseif k == "focus" then
        if v ~= nil then error("editor: st.focus is the core's: its act turns it on", 2) end
        if copy.focus ~= nil then ED.act({ act = "unfocus", shown = false }) end
        return
      elseif k == "radial" then
        error("editor: st.radial is the core's: the act note_radial opens it", 2)
      elseif k == "setup" then
        error("editor: st.setup is the core's: PV.setup_open opens it, ED.setup closes it", 2)
      elseif k == "sel_piece" then
        if v ~= nil and type(v.tick) ~= "number" then error("editor: st.sel_piece with no tick", 2) end
        local tick = v and v.tick or nil
        if copy.piece_tick ~= tick then copy.piece_tick = set("piece_tick", tick) end
        return
      end
      if k == "sel_bars" then
        if v == nil then
          if copy.sel_bars ~= nil then ED.bars({ op = "clear" }) end   -- (none already: nothing to ask)
          return
        end
        local a, b = v.a, v.b
        if not (a and b and a.staff and b.staff) then error("editor: st.sel_bars set by key: give { a = { staff, bar }, b = ... }", 2) end
        return ED.bars({ op = "set", a = { staff = a.staff, bar = a.bar }, b = { staff = b.staff, bar = b.bar } })
      end
      if not owned[k] then return rawset(t, k, v) end
      if copy[k] ~= v then copy[k] = set(k, v) end
    end,
  })
end

-- this editor's state's id in the core (the tests read it there)
function ED.id() return id end

function ED.frame()
  if not copy then return end
  local v = reaper.ScoreCore_EditorVersion(id)       -- (also: this editor the one the keys go to)
  if v == version then return end
  version = v
  take()
end

return ED
