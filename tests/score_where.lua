-- Where the score's things are drawn in the window, for the tests to point at: the script has no use
-- for these since what's under the mouse and the scroll are the core's (core/score_core/src/under.rs,
-- editor.rs's Window, select_acts.rs's line_rect; docs/HOSTS.md phase 7 step 3, the eighteenth and
-- twenty-third groups), so the pages' places are worked out here again. They ask the running script (its
-- st and PV, by its deferred function's upvalues; or WH.given, { st, PV }) for its view and its lines.
local WH = {}

local function script()
  if WH.given then return WH.given[1], WH.given[2] end
  local st, PV = MOCK.ST, MOCK.PV
  for i = 1, MOCK.deferred and 255 or 0 do
    local n, v = debug.getupvalue(MOCK.deferred, i)
    if not n then break end
    if n == "st" then st = v elseif n == "PV" then PV = v end
  end
  return st, PV
end
-- The pages side by side (A4 portrait, 12 mm of margin), 24 points between them and 20 around, centred
-- while they fit: the first one's left edge and their top in the window; pixels a mm, pixels a point
function WH.origin()
  local st, PV = script()
  local v, mm = PV.view(), st.sp / st.pages.space
  local function px(n) return math.floor(n * v.ui + 0.5) end
  local row = st.pages.count * 210 * mm + (st.pages.count - 1) * px(24)
  return v.gutter + math.max(px(20), (v.w - v.gutter - row) / 2) - st.scroll_x, v.toolbar + px(20) - st.scroll_y, mm, px
end
-- a line (system) in the window: its band x, y, w, h and where the score's origin falls for it
function WH.system_rect(sy)
  local st = script()
  local left, top, mm, px = WH.origin()
  local x, y = left + (sy.page - 1) * (210 * mm + px(24)) + 12 * mm, top + 12 * mm + sy.y * st.sp
  local content = ((sy.names_w or 0) + st.layout.left + (sy.header and sy.header.width or 0)) * st.sp
  return x, y, (210 - 24) * mm, (sy.h or st.layout.height) * st.sp, x + content - sy.xa * st.sp, y
end
-- the line showing score x (layout units)
function WH.system_of(x)
  local list = script().pages.systems
  for _, sy in ipairs(list) do if x < sy.xb then return sy end end
  return list[#list]
end
-- the line showing score x, its bands as its drawing takes them, where the score's origin falls for it
local function line(st, x)
  local sy = WH.system_of(x)
  local _, _, _, _, ox, oy = WH.system_rect(sy)
  return sy, WH.line_fold(sy, st.layout), ox, oy
end
-- A line's bands (staves hidden, or moved by hand) as its drawing takes them, worked out here again (the
-- core's: render.rs's Fold): dy[i], how far up staff i's drawing goes (nil: a hidden staff's); smooth(y),
-- what's across the staves (a beam), from one shown staff's to the next's in between; nil without bands
function WH.line_fold(sy, lay)
  if not sy.bands then return nil end
  local dy, ax, ad = {}, { lay.staves[1].top - 0.25 }, { 0 }
  for i, s in ipairs(lay.staves) do
    if not (sy.hidden and sy.hidden[i]) then
      dy[i] = sy.bands[#sy.bands].dy
      for _, b in ipairs(sy.bands) do if s.top + 2 < b.y2 then dy[i] = b.dy break end end
      ax[#ax + 1], ad[#ad + 1] = s.top - 0.25, dy[i]
      ax[#ax + 1], ad[#ad + 1] = s.top + 4.25, dy[i]
    end
  end
  local function smooth(y)
    if y <= ax[1] then return ad[1] end
    for k = 2, #ax do
      if y < ax[k] then return ad[k - 1] + (ad[k] - ad[k - 1]) * (y - ax[k - 1]) / (ax[k] - ax[k - 1]) end
    end
    return ad[#ad]
  end
  return { dy = dy, smooth = smooth }
end
-- how far up a beam across the staves is drawn at t (0 its first end, 1 its last)
function WH.beam_dy(m, t, fold)
  local a, b = fold.smooth(m.bm[1]), fold.smooth(m.bm[2])
  return a + (b - a) * t
end
-- the staff a marking is drawn with (a beam or a flag whose notes all cross: the other one)
local function mark_staff(st, m)
  if m.kind == "tempo" or not m.staff then return nil end
  if (m.kind ~= "beam" and m.kind ~= "flag") or m.bm then return m.staff end
  local first = require("score_query").notes(st.layout, { staff = m.staff, tick = m.tick, voice = m.voice or 1 })[1]
  return m.staff + (first and first.ev.cross or 0)
end

-- how far down a line a point laid out at y is, by its bands
function WH.folded(sy, y)
  if not sy.bands then return y end
  for _, b in ipairs(sy.bands) do if y < b.y2 then return math.max(b.y1, y) - b.dy end end
  local last = sy.bands[#sy.bands]
  return last.y2 - last.dy
end
-- a point of the score (layout units), where its line's bands have it
function WH.screen_of(x, y)
  local st = script()
  local sy, _, ox, oy = line(st, x)
  return ox + x * st.sp, oy + WH.folded(sy, y) * st.sp
end
-- a point of marking m's: moved with its staff
function WH.mark_screen_of(m, x, y)
  local st = script()
  local _, fold, ox, oy = line(st, x)
  return ox + x * st.sp, oy + (y - (fold and fold.dy[mark_staff(st, m)] or 0)) * st.sp
end
-- anchor k of a beam or a flag (across the staves: where its room puts it)
function WH.anchor_screen(m, k)
  local st = script()
  local x, y = m.anchors[2 * k - 1], m.anchors[2 * k]
  local _, fold, ox, oy = line(st, x)
  local up = fold and (m.bm and WH.beam_dy(m, (k - 1) / math.max(1, #m.anchors // 2 - 1), fold) or fold.dy[mark_staff(st, m)]) or 0
  return ox + x * st.sp, oy + (y - up) * st.sp
end

-- the breaks set by hand that a page line ends with: { bar (0-based), kind, the middle of its mark in the
-- window }
function WH.breaks()
  local st = script()
  local out, set = {}, load(reaper.ScoreCore_ProjectRead("breaks"))()
  for _, sy in ipairs(st.pages.systems) do
    local k = set[sy.m2 - 1]
    if k and k ~= "keep" then
      local _, _, _, _, ox, oy = WH.system_rect(sy)
      out[#out + 1] = { bar = sy.m2 - 1, kind = k, x = ox + (sy.xb - 1.4) * st.sp, y = oy + (st.layout.staves[1].top - 2.6) * st.sp }
    end
  end
  return out
end

-- the notehead, and the marking, laid out at (x, y)
function WH.note_at(_lay, x, y)
  local i = reaper.ScoreCore_NoteAt(x, y)
  return i > 0 and require("score_query").hits({ i })[1] or nil
end
function WH.mark_at(lay, x, y)
  local i = reaper.ScoreCore_MarkAt(x, y)
  return i > 0 and require("score.core").marks(lay, { i })[1] or nil
end
-- the ribbon's buttons and tabs as they're laid out now, { id, x, y, w, h }
function WH.boxes()
  local _, PV = script()
  return require("score.editor").ribbon({ op = "frame", mx = gfx.mouse_x, my = gfx.mouse_y, view = PV.view() }).boxes
end
-- A button of the ribbon pressed as the user does, by its name (its tab shown for it, then the one that
-- was), or one of its tabs right-clicked (view, score, layout, filter: its menu)
function WH.ribbon(name)
  local st, PV = script()
  local mx, my, was = gfx.mouse_x, gfx.mouse_y, st.ribbon_tab
  local function over(id)
    for _, b in ipairs(WH.boxes()) do
      if b.id == id then gfx.mouse_x, gfx.mouse_y = b.x + b.w / 2, b.y + b.h / 2 return true end
    end
  end
  local function press(cap)
    local held = gfx.mouse_cap
    gfx.mouse_cap = cap
    PV.handle_mouse()
    gfx.mouse_cap = 0
    PV.handle_mouse()
    gfx.mouse_cap = held
  end
  local found = over("tab:" .. name)
  if found then press(2) else
    for _, tab in ipairs({ was, "view", "score", "layout", "filter" }) do
      st.ribbon_tab = tab
      found = over(name)
      if found then press(1) break end
    end
    st.ribbon_tab = was
  end
  gfx.mouse_x, gfx.mouse_y = mx, my
  assert(found, "no " .. name .. " on the ribbon")
end
-- where a button of the ribbon is ("tab:score": a tab), its middle: x, y
function WH.button(id)
  for _, b in ipairs(WH.boxes()) do if b.id == id then return b.x + b.w / 2, b.y + b.h / 2 end end
end

return WH
