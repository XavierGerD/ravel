-- What the tests ask of a laid out score: the notes (the layout's hits: a notehead each, a tied note one
-- per piece) and markings at a point, in a box, in a passage; a note's pieces; times and places (x_at,
-- tick_at); the clef at a time. (The editor's score/query.lua until its last question moved to the core:
-- docs/HOSTS.md phase 7 step 3, the twenty-second group.) Positions in layout units (staff spaces), ticks
-- the score's.
--
-- A hit: { x1, y1, x2, y2, staff, ev = { tick, dur, voice, cross, base, dots, tuplet, stem },
-- note = { id = { take, index }, sel, pitch, pos, tie_start, tie_end } }. A marking: { kind,
-- staff, tick, label or name, x1, y1, x2, y2, curve = { pts } for a slur, ... }.
local W = require("score.wire")
local PT = require("score.port")
local Q = {}

-- A track's or a take's name in the core's layout is its pointer in hexadecimal. The fake REAPER's is a
-- number of its own (tools/luaenv.py)
function Q.name_of(obj)
  if __HANDLE then return string.format("%x", __HANDLE(obj)) end
  return string.format("%x", tonumber((string.format("%p", obj):gsub("^0[xX]", "")), 16))
end
local known = {}
function Q.obj_of(name)
  if name == nil then return nil end
  if __OBJ then return __OBJ(tonumber(name, 16)) end
  if not known[name] then
    for i = 0, reaper.CountTracks(0) - 1 do
      local tr = reaper.GetTrack(0, i)
      known[Q.name_of(tr)] = tr
      for k = 0, reaper.CountTrackMediaItems(tr) - 1 do
        local take = reaper.GetActiveTake(reaper.GetTrackMediaItem(tr, k))
        if take then known[Q.name_of(take)] = take end
      end
    end
  end
  return known[name]
end
-- the MIDI profiles' folders (the editor's own, in the core: ""; the user's), and the core told of them
-- (once), as the editor does when it opens
Q.FACTORY_DIR = ""
function Q.profile_dir() return reaper.GetResourcePath() .. "/ScoreEditor/MIDI Profiles" end
local given = false
function Q.give_profiles()
  if given or not reaper.ScoreCore_LanesProfiles then return end
  reaper.ScoreCore_LanesProfiles(Q.FACTORY_DIR .. "\n" .. Q.profile_dir())
  given = true
end
-- the project's score read and laid out in the core, as an editor's frame does (id: the editor's, the
-- script's own else): its layout
function Q.lay(id)
  id = id or require("score.editor").id()
  Q.give_profiles()
  local r = PT.chunk(reaper.ScoreCore_EditorFrame(W.json({ id = id, op = "lay" })), "ScoreCore_EditorFrame")
  if not r.laid then error("lay: no score: " .. tostring(load(reaper.ScoreCore_EditorState())().message), 0) end
  return (require("score.core").layout())
end

local function takes_back(n) if n and n.id then n.id.take = Q.obj_of(n.id.take) end end
-- a hit's or a marking's event, one table each among those asked for together
local function event(evs, t)
  local ev = t.ev
  if not (ev and t.ev_key) then return ev end
  if evs[t.ev_key] then return evs[t.ev_key] end
  for _, n in ipairs(ev.notes or {}) do takes_back(n) end
  for _, g in ipairs(ev.graces or {}) do takes_back(g) end
  evs[t.ev_key] = ev
  return ev
end
-- the hits at these places, in that order
function Q.hits(list)
  local out, evs = {}, {}
  if #list == 0 then return out end
  for k, t in ipairs(PT.chunk(reaper.ScoreCore_Hits(table.concat(list, " ")), "hits")) do
    t.ev = event(evs, t)
    takes_back(t.note)
    out[k] = t
  end
  return out
end

-- a filter (Q.notes', Q.marks') as JSON: its sets as lists; a box's open side (-math.huge, math.huge) as
-- a number past any place (W.json sends an infinite number as null, and the core reads a box with
-- a null side as no box at all: a rubber band on the pages took the whole score)
local function finite(v) return (v == math.huge and 1e300) or (v == -math.huge and -1e300) or v end
local function filter(f)
  local g = {}
  for k, v in pairs(f) do g[k] = v end
  for _, k in ipairs({ "kinds", "skip" }) do
    if type(g[k]) == "table" then
      local l = {}
      for name, on in pairs(g[k]) do if on then l[#l + 1] = name end end
      g[k] = l
    end
  end
  for _, k in ipairs({ "box", "centre" }) do
    local b = g[k]
    if type(b) == "table" then g[k] = { x1 = finite(b.x1), y1 = finite(b.y1), x2 = finite(b.x2), y2 = finite(b.y2) } end
  end
  return W.json(g)
end

-- note ref's hits ({ take, index }: a tied note shows a notehead per piece), in time order
function Q.pieces(_lay, ref)
  return Q.hits(PT.chunk(reaper.ScoreCore_Pieces(Q.name_of(ref.take), ref.index), "pieces"))
end

-- The hits that fit f (any of these, all that are given): ids (only notes the editor can select),
-- starts (a tied note's first piece only), staff (on that staff), s1, s2 (staves), shown (drawn
-- on that staff: crossed in from the other staff of the instrument too), voice, tick (starting
-- then), t1, t2 (starting from t1, before t2; t2_in: up to t2), box = { x1, y1, x2, y2 } (its
-- notehead touching it). Layout order.
function Q.notes(_lay, f)
  return Q.hits(PT.chunk(reaper.ScoreCore_FindNotes(filter(f)), "notes"))
end

-- The markings that fit f: kinds (a set), skip (a set of kinds left out), staff, s1, s2 (staves;
-- a marking of no staff, a tempo mark, is in any), t1, t2 (its tick from t1, before t2), centre =
-- { x1, y1, x2, y2 } (its middle inside it), match = { kind, staff, tick, label } (that one).
-- Layout order. The records are the editor's own (score/core.lua's marks: one table each per layout).
function Q.marks(lay, f)
  return require("score.core").marks(lay, PT.chunk(reaper.ScoreCore_FindMarks(filter(f)), "marks"))
end

-- times and places, the clef at a time
function Q.x_at(_lay, tick) return reaper.ScoreCore_XAt(tick) end   -- (the core keeps the time map)
function Q.tick_at(_lay, x) return reaper.ScoreCore_TickAt(x) end
-- the clef of staff si at tick (its changes applied)
function Q.clef_at(lay, si, tick)
  local s = lay.staves[si]
  local name = s.clef
  for _, c in ipairs(s.clef_changes or {}) do if c.tick <= tick then name = c.clef else break end end
  return name
end

return Q
