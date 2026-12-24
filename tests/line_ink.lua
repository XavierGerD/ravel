-- A page line's ink (B59), from its drawing as the view gets it (the core's, else PV.nv_line's): for
-- each millimetre across, the highest and lowest y anything is drawn at, in mm from the line's
-- corner: { [column] = { top, bottom } }. The editor's own Lua measure, kept for the tests since the
-- least room over a line is the core's alone (spacing.rs, docs/HOSTS.md phase 6 step 23): their
-- checks stay apart from it. Loaded by tests/test_editing.py and others (MOCK.ST, MOCK.PV captured).
function MOCK.line_ink(k, sy)
  local st, PV, G = MOCK.ST, MOCK.PV, require("score_glyphs")
  local text = (st.layout.core and reaper.ScoreCore_Line(k, 0)) or PV.nv_line(st.layout, sy) or ""
  if not MOCK.cp_glyph then
    MOCK.cp_glyph = {}
    for _, g in pairs(G.glyphs) do if g.cp then MOCK.cp_glyph[g.cp] = g end end
  end
  local music = G.font:gsub(" ", "_")
  local cols = {}
  local inf = math.huge
  local clips = { { -inf, -inf, inf, inf } }          -- (K ... U, nested: each within the one before)
  local cx1, cy1, cx2, cy2 = -inf, -inf, inf, inf
  local function put(x, y1, y2)
    if x < cx1 or x > cx2 then return end
    y1, y2 = math.max(y1, cy1), math.min(y2, cy2)
    if y1 > y2 then return end
    local c = math.floor(x)
    local e = cols[c]
    if e then e[1], e[2] = math.min(e[1], y1), math.max(e[2], y2) else cols[c] = { y1, y2 } end
  end
  local function span(x1, x2, y1, y2)
    x1, x2 = math.max(x1, cx1), math.min(x2, cx2)
    for c = math.floor(x1), math.floor(x2) do put(math.max(c, x1), y1, y2) end
  end
  local function seg(xa, ya, xb, yb)
    local t0, t1, dx, dy = 0, 1, xb - xa, yb - ya       -- (cut to the clip first: Liang-Barsky)
    local function edge(p, q)
      if p == 0 then return q >= 0 end
      local r = q / p
      if p < 0 then t0 = math.max(t0, r) else t1 = math.min(t1, r) end
      return t0 <= t1
    end
    if not (edge(-dx, xa - cx1) and edge(dx, cx2 - xa) and edge(-dy, ya - cy1) and edge(dy, cy2 - ya)) then return end
    xa, ya, xb, yb = xa + dx * t0, ya + dy * t0, xa + dx * t1, ya + dy * t1
    local n = math.max(1, math.ceil(math.abs(xb - xa) / 0.5))
    for i = 0, n do put(xa + (xb - xa) * i / n, ya + (yb - ya) * i / n, ya + (yb - ya) * i / n) end
  end
  local function music_ink(s, em, x, y)                -- (a music font's glyphs, baseline at y: their boxes)
    local u = em / G.em                                -- (mm per staff space, at this glyph's size)
    for _, cp in utf8.codes(s) do
      local g = MOCK.cp_glyph[cp]
      if g then
        span(x + g.x0 * u, x + g.x1 * u, y - g.y1 * u, y - g.y0 * u)
        x = x + (g.adv or 0) * u
      else
        span(x, x + em * 0.6, y - em * 0.8, y + em * 0.25)
        x = x + em * 0.6
      end
    end
  end
  local white = false
  for l in text:gmatch("[^\n]+") do
    local t = l:sub(1, 1)
    if t == "K" then
      local x, y, w, h = l:match("^K (%S+) (%S+) (%S+) (%S+)")
      x, y, w, h = tonumber(x), tonumber(y), tonumber(w), tonumber(h)
      if x and y and w and h then
        cx1, cy1, cx2, cy2 = math.max(cx1, x), math.max(cy1, y), math.min(cx2, x + w), math.min(cy2, y + h)
        clips[#clips + 1] = { cx1, cy1, cx2, cy2 }
      end
    elseif t == "U" then
      if #clips > 1 then clips[#clips] = nil end
      cx1, cy1, cx2, cy2 = table.unpack(clips[#clips])
    elseif t == "C" then
      local r, g, b = l:match("^C (%S+) (%S+) (%S+)")
      white = tonumber(r) == 1 and tonumber(g) == 1 and tonumber(b) == 1
    elseif white then                                  -- (the paper: no ink)
    elseif t == "R" then
      local x, y, w, h = l:match("^R (%S+) (%S+) (%S+) (%S+)")
      x, y, w, h = tonumber(x), tonumber(y), tonumber(w), tonumber(h)
      span(x, x + w, y, y + h)
    elseif t == "L" then
      local a, b, c, e = l:match("^L (%S+) (%S+) (%S+) (%S+)")
      seg(tonumber(a), tonumber(b), tonumber(c), tonumber(e))
    elseif t == "G" then
      local v = {}
      for n in l:sub(3):gmatch("%S+") do v[#v + 1] = tonumber(n) end
      local n = v[1] or 0
      for i = 0, n - 1 do
        local j = (i + 1) % n
        seg(v[2 + 2 * i], v[3 + 2 * i], v[2 + 2 * j], v[3 + 2 * j])
      end
    elseif t == "E" then
      local face, em, x, y, hex = l:match("^E (%S+) (%S+) %S+ %S+ (%S+) (%S+) (%x*)")
      em, x, y = tonumber(em), tonumber(x), tonumber(y)
      local s = (hex or ""):gsub("%x%x", function(h) return string.char(tonumber(h, 16)) end)
      if face == music then music_ink(s, em, x, y)
      else
        span(x, x + em * 0.6 * math.max(1, utf8.len(s) or #s), y - em * 0.8, y + em * 0.25)
      end
    elseif t == "T" then
      local face, size, x, y, hex = l:match("^T (%S+) (%S+) %S+ %S+ (%S+) (%S+) (%x*)")
      size, x, y = tonumber(size), tonumber(x), tonumber(y)
      if face == music then                            -- (a music glyph as text, without the view's glyphs
        local m = { 2.012, 2.012 }                     --  (GDI, macOS): its cell back to its em and baseline,
        local em = size / (m[1] + m[2])                --  not the whole cell, 4 spaces tall)
        music_ink((hex or ""):gsub("%x%x", function(h) return string.char(tonumber(h, 16)) end), em, x, y + em * m[1])
      else
        span(x, x + size * 0.55 * math.max(1, #(hex or "") // 2), y, y + size)
      end
    end
  end
  return cols
end
-- the least room by hand over line sy (its "line" gap, spaces) the core allows (spacing.rs's room)
function MOCK.line_room_min(sy)
  local k
  for i, s in ipairs(MOCK.ST.pages.systems) do if s == sy then k = i end end
  return assert(load(reaper.ScoreCore_Spacing(string.format('{"k":%d}', k or 0))))()
end
