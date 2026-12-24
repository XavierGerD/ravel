-- What the tests read and write of the score's data beside the editor, through the core's calls: the
-- script itself has no use for these since the port (docs/HOSTS.md phase 7; were score/source.lua's and
-- score/lanes.lua's).
local PT = require("score.port")
local S = { EXT = "ScoreEditor" }                -- (a track's and a take's data: P_EXT:ScoreEditor.key)
local SR = S

-- the notation lanes' switch (ExtState ScoreEditor/notation_lanes, "0" off), the MIDI profiles' folders
-- (the editor's own, the user's) and the core told of them
local LN = {}
function LN.enabled() return reaper.ScoreCore_LanesView ~= nil and reaper.GetExtState("ScoreEditor", "notation_lanes") ~= "0" end
local Q = require("score_query")
LN.FACTORY_DIR, LN.profile_dir, LN.give_profiles = Q.FACTORY_DIR, Q.profile_dir, Q.give_profiles

-- a track or a take by its name in the score the core lays out (its pointer), and the name
SR.name_of, SR.obj_of = Q.name_of, Q.obj_of

local function reads(op, obj, n)
  local r = reaper.ScoreCore_Reads(op, obj, n or 0)
  if not r or (r < 0 and op ~= "control") then error("reads: " .. op .. ": " .. tostring(reaper.ScoreCore_Error and reaper.ScoreCore_Error()), 0) end
  return r
end
-- Each take's written layer kept in step with what of the MIDI is the score's, by the core
-- (core/score_core/src/sync.rs, ScoreCore_SyncLayers; the Lua's own gone since 2026-12-11,
-- docs/HOSTS.md phase 6 step 9): a take the Score Editor sees for the first time gets one from
-- its MIDI (as the score reads it now), or what the track's other takes wrote for its notes (an
-- item split off, or glued); afterwards a note deleted in the MIDI leaves it, one added there (or
-- moved further than a 32nd) joins it as it is, a pitch changed there is its pitch; the
-- performance (exact length, small shifts, velocity, mute) stays as written. Not while a take is
-- recorded or open in the MIDI editor (it catches up after), and only takes whose MIDI or layer
-- changed. Not an undo step: only the score's own record is written.
function S.sync_layers(tracks)
  if reaper.GetPlayState() & 4 == 4 then return end
  local ed = reaper.MIDIEditor_GetActive and reaper.MIDIEditor_GetActive()
  local open = ed and reaper.MIDIEditor_GetTake(ed)
  local linked = LN.enabled() and 1 or 0           -- (the Link mode on the notes: MIDI_PROFILES.md step 5)
  for _, tr in ipairs(tracks) do reaper.ScoreCore_SyncLayers(tr, open, linked) end
end

-- The score's reading outside the editor (its own frame's: score_ffi's read_score, the same steps on the
-- same calls): the tracks shown and each one's reading key (collect.rs), a track read again when its key
-- moved, its notes and CC events naming their takes.
local read_cache = setmetatable({}, { __mode = "k" })     -- track -> { key, input, last }

-- One staff's input (S.collect's body for one track; hand: the keyboard it is a hand of, its
-- hands' tracks), read by the core (core/score_core/src/input.rs, ScoreCore_SourceInput:
-- docs/HOSTS.md phase 3; the Lua's own gone since 2026-12-11, phase 6): the input, the score's
-- end it reaches and its default clef (the lanes' events found differing from the MIDI, and whether
-- its markings have no MIDI profile to play them, the core keeps with it). A keyboard's hands go as their tracks'
-- indexes; the notes and CC events come back naming their take by their item's index (and the CC
-- events their track: 0 this one, else its hand's number). The current project's.
function S.read_input(_proj, tr, hand)
  local spec = ""
  if hand then
    local idx = {}
    for i, ht in ipairs(hand) do idx[i] = string.format("%d", math.floor(reaper.GetMediaTrackInfo_Value(ht, "IP_TRACKNUMBER") + 0.5) - 1) end
    spec = hand.name .. "\n" .. table.concat(idx, ",")
  end
  local r = PT.chunk(reaper.ScoreCore_SourceInput(tr, spec), "ScoreCore_SourceInput")
  local function trk(k) return k == 0 and tr or hand[k] end
  local takes = {}
  local function take_of(t, item)
    takes[t] = takes[t] or {}
    local take = takes[t][item]
    if not take then take = reaper.GetActiveTake(reaper.GetTrackMediaItem(t, item)); takes[t][item] = take end
    return take
  end
  local input = r.input
  input.track = tr
  for _, n in ipairs(input.notes) do
    n.id = { take = take_of(tr, n.item), index = n.index }
    n.item, n.index = nil, nil
  end
  for _, lanes in ipairs({ input.cc, input.cc.v2 }) do
    for k, list in pairs(lanes) do
      if k ~= "v2" then
        for _, e in ipairs(list) do
          if e.trk then
            e.id = { take = take_of(trk(e.trk), e.item), index = e.index }
            e.trk, e.item, e.index = nil, nil, nil
          end
        end
      end
    end
  end
  return input, r.last
end

-- The instruments shown. Returns their inputs, the tick their music ends at (its notes and items:
-- the core's rebuild reads the score's bars and tempo markings up to there), their tracks. id: the
-- editor's (ED.id), whose Focus on staves narrows what's shown, and which says why when nothing is
-- (st.message; core/score_core/src/shown.rs); nil: every instrument shown.
function S.collect(proj, id)
  if LN.enabled() then LN.give_profiles() end     -- (changed since: every track read again)
  -- the tracks shown, each one's keyboard (hand_of[i]), the profiles seeded and each track's reading
  -- key (keys[i]): the core's plan (S.collect_plan, below)
  local tracks, hand_of, keys = S.collect_plan(id)
  local inputs, last = {}, 0
  for i, tr in ipairs(tracks) do
    local rkey = keys[i]
    local cached = read_cache[tr]
    if cached and cached.key == rkey then                   -- (unchanged since the last reading)
      inputs[#inputs + 1] = cached.input
      last = math.max(last, cached.last)
      goto next_track
    end
    do
    local hand = hand_of[i]
    local input, track_last = S.read_input(proj, tr, hand)
    inputs[#inputs + 1] = input
    last = math.max(last, track_last)
    read_cache[tr] = { key = rkey, input = input, last = track_last }
    end
    ::next_track::
  end
  reads("collected")                             -- (what's read is REAPER's as of now)
  return inputs, last, tracks
end

function S.credits(_proj) return PT.chunk(reaper.ScoreCore_ProjectRead("credits"), "ScoreCore_ProjectRead") end

-- Which tracks the score shows, read by the core (core/score_core/src/tracks.rs,
-- ScoreCore_SourceTracks: docs/HOSTS.md phase 3; the Lua's own gone since 2026-12-11, phase 6):
-- the tracks, their folders, items and effects, the tracks named by index. The current project's.
-- Tracks to show, in project order. Every MIDI track that isn't hidden.
function S.tracks(_proj)
  local out = {}
  for i, ix in ipairs(PT.chunk(reaper.ScoreCore_SourceTracks("tracks"), "ScoreCore_SourceTracks")) do
    out[i] = assert(reaper.GetTrack(0, ix), "no track")
  end
  return out
end

-- (the writes { index, key, value } made as the layout's quiet ones)
local function quiet_writes(writes)
  for _, w in ipairs(writes) do
    local tr = assert(reaper.GetTrack(0, w[1]), "no track")
    if reaper.ScoreCore_UndoTrack then reaper.ScoreCore_UndoTrack(tr, w[2], w[3], 1)
    else reaper.GetSetMediaTrackInfo_String(tr, "P_EXT:" .. S.EXT .. "." .. w[2], w[3], true) end
  end
end

-- S.collect around the readings, worked out by the core (core/score_core/src/collect.rs,
-- ScoreCore_Collect: docs/HOSTS.md phase 3; the Lua's own gone since 2026-12-11, phase 6): the
-- tracks shown (an editor's, id: its focus; nil: every one), the keyboards (a keyboard instrument written as a folder of tracks, e.g. "Piano" with "R.H." and
-- "L.H.": one braced instrument under the folder's name, a staff per track) and each track's reading key;
-- S.collect reads a track again when its key moved. The current project's.
-- The tracks, each one's keyboard (hand_of[i], its hands' tracks with their name), its reading key.
function S.collect_plan(id)
  local p = PT.chunk(reaper.ScoreCore_Collect(id and string.format('{"id":%d}', id) or "{}"), "ScoreCore_Collect")
  local tracks, hands = {}, {}
  for i, ix in ipairs(p.tracks) do tracks[i] = assert(reaper.GetTrack(0, ix), "no track") end
  for g, hd in ipairs(p.hands) do
    local h = { name = hd.name }
    for j, ix in ipairs(hd) do h[j] = assert(reaper.GetTrack(0, ix), "no track") end
    hands[g] = h
  end
  local hand_of = {}
  for i = 1, #tracks do hand_of[i] = p.hand_of[i] and hands[p.hand_of[i]] or nil end
  return tracks, hand_of, p.keys
end

-- a track's Score Editor data, set
function SR.ext_set(track, key, value) reaper.GetSetMediaTrackInfo_String(track, "P_EXT:" .. S.EXT .. "." .. key, value or "", true) end
-- the interval a track is written in (none: automatic, from its instrument's name), as the core reads it
function SR.transposition(track) return PT.chunk(reaper.ScoreCore_TrackRead(track, "transposition:"), "ScoreCore_TrackRead") end
function SR.set_hidden(track, hidden) SR.ext_set(track, "hidden", hidden and "1" or "") end

-- the CCs the score reads (input.rs's READ_CCS), and the notation lanes a track's takes keep, as the core
-- takes them: those and the dynamics' (CC11)
SR.READ_CCS = { 15, 16, 18, 19, 20, 24, 25, 64, 102, 103, 111 }
function SR.lane_list(track)
  local parts = {}
  for i, c in ipairs(SR.READ_CCS) do parts[i] = string.format("%d", c) end
  parts[#parts + 1] = "11"
  return table.concat(parts, ",")
end

local function active_take(track, item) return reaper.GetActiveTake(reaper.GetTrackMediaItem(track, item)) end

-- the notes of a track in ticks, as the score reads them; id: its MIDI note, { take, index }
function SR.notes(_proj, track)
  local list, takes = PT.chunk(reaper.ScoreCore_SourceNotes(track), "ScoreCore_SourceNotes"), {}
  for _, n in ipairs(list) do
    takes[n.item] = takes[n.item] or active_take(track, n.item)
    n.id, n.item, n.index = { take = takes[n.item], index = n.index }, nil, nil
  end
  return list, {}
end

-- the CC events of a track in ticks: { [cc] = { {t, v, shape, id}, ... } } for the CCs in `wanted`,
-- those of voice 2's channel in out.v2 the same way
function SR.ccs(_proj, track, wanted)
  local lane_list = LN.enabled() and SR.lane_list(track)
  if lane_list then LN.give_profiles() end
  local w = {}
  for k, on in pairs(wanted) do if on and math.type(k) == "integer" then w[#w + 1] = string.format("%d", k) end end
  local r = PT.chunk(reaper.ScoreCore_SourceCcs(track, lane_list or "", table.concat(w, ",")), "ScoreCore_SourceCcs")
  local takes = {}
  for _, lanes in ipairs({ r.lanes, r.v2 }) do
    for _, list in pairs(lanes) do
      for _, e in ipairs(list) do
        if e.item then
          takes[e.item] = takes[e.item] or active_take(track, e.item)
          e.id, e.item, e.index = { take = takes[e.item], index = e.index }, nil, nil
        end
      end
    end
  end
  r.lanes.v2 = r.v2
  return r.lanes
end

-- a take's Score Editor data as one string (what the content key is made of)
function SR.take_data(take) return (assert(reaper.ScoreCore_TakeData(take), "reads: no take data")) end
-- a staff's key in the project's data (hide_staves, line_gaps)
function SR.staff_id(track, part)
  if type(track) == "string" then track = SR.obj_of(track) end   -- (a staff's in the layout)
  return reaper.GetTrackGUID(track) .. ":" .. (part or 0)
end

-- what a track, the project and a take keep, as the core reads it (track.rs, project.rs, take.rs)
for _, name in ipairs({ "clef_changes", "ottavas", "lyrics", "slur_shapes", "slur_flips", "mark_offsets", "text_pins" }) do
  SR[name] = function(track, which)
    return PT.chunk(reaper.ScoreCore_TrackRead(track, name .. ":" .. (which or "")), "ScoreCore_TrackRead")
  end
end
for _, name in ipairs({ "hide_staves", "line_gaps", "bar_widths", "tempo_text", "hidden_marks" }) do
  SR[name] = function(_proj) return PT.chunk(reaper.ScoreCore_ProjectRead(name), "ScoreCore_ProjectRead") end
end
for _, name in ipairs({ "spellings", "looks", "graces", "ornaments", "custom_marks" }) do
  SR[name] = function(take) return PT.chunk(reaper.ScoreCore_TakeRead(take, name), "ScoreCore_TakeRead") end
end

-- the writers, set up as the user's own data would be: each write made through REAPER
local function jhex(v) return '"' .. (tostring(v or ""):gsub(".", function(c) return string.format("%02x", c:byte()) end)) .. '"' end
-- (a number as Lua has it: an integer without a point, a float with one; not finite: an error)
local function jlnum(v)
  if type(v) ~= "number" then return "null" end
  if math.type(v) == "integer" then return string.format("%d", v) end
  if v ~= v or v == math.huge or v == -math.huge then error("a number that isn't finite", 0) end
  local t = string.format("%.17g", v)
  return t:find("[%.e]") and t or (t .. ".0")
end
local function project_write(op)
  for _, w in ipairs(PT.chunk(reaper.ScoreCore_ProjectWrite(op), "ScoreCore_ProjectWrite")) do
    reaper.SetProjExtState(0, S.EXT, w.key, w.value)
  end
end
local function keys(set)
  local out = {}
  for k in pairs(set or {}) do out[#out + 1] = jhex(k) end
  return "[" .. table.concat(out, ",") .. "]"
end
function SR.set_hidden_marks(_, set) project_write(string.format('{"op":"hidden_marks","keys":%s}', keys(set))) end
function SR.set_hide_staves(_, set) project_write(string.format('{"op":"hide_staves","keys":%s}', keys(set))) end
function SR.set_breaks(_, map)
  local m = {}
  for n, k in pairs(map) do m[#m + 1] = "[" .. jlnum(n) .. "," .. jhex(k) .. "]" end
  project_write(string.format('{"op":"breaks","map":[%s],"holds":null}', table.concat(m, ",")))
end
function SR.set_line_gap(_, key, spaces)
  project_write(string.format('{"op":"line_gap","key":%s,"spaces":%s}', jhex(key), jlnum(spaces)))
end
function SR.scale_bar_widths(_, ticks, by)
  local t = {}
  for i, v in ipairs(ticks) do t[i] = jlnum(v) end
  project_write(string.format('{"op":"bar_widths","ticks":[%s],"by":%s}', table.concat(t, ","), jlnum(by)))
end
-- the credits, { title, subtitle, composer, lyricist }
function SR.set_credits(_, c)
  local f = {}
  for i, k in ipairs({ "title", "subtitle", "composer", "lyricist" }) do f[i] = string.format('"%s":%s', k, c[k] and jhex(c[k]) or "null") end
  project_write('{"op":"credits",' .. table.concat(f, ",") .. "}")
end
local function track_write(track, op)
  local plan = PT.chunk(reaper.ScoreCore_TrackWrite(track, op), "ScoreCore_TrackWrite")
  for _, w in ipairs(plan.writes) do
    if w.item then reaper.GetSetMediaItemTakeInfo_String(active_take(track, w.item), "P_EXT:" .. S.EXT .. "." .. w.key, w.value, true)
    else SR.ext_set(track, w.key, w.value) end
  end
  return plan.ret
end
-- the slur starting at tick of a staff's list ("slurs"; a grand staff's: "slurs_upper"...) reshaped (offsets:
-- how far its four control points are moved from where the layout puts them, 8 numbers in staff spaces;
-- none: its own shape), or turned to the other side of its notes, or back
function SR.set_slur_shape(track, which, tick, offsets)
  local o = {}
  for i, v in ipairs(offsets or {}) do o[i] = jlnum(v) end
  return track_write(track, string.format('{"op":"slur_shape","which":"%s","tick":%s,"offsets":%s}', which, jlnum(tick),
                                          offsets and ("[" .. table.concat(o, ",") .. "]") or "null"))
end
function SR.toggle_slur_flip(track, which, tick)
  return track_write(track, string.format('{"op":"slur_flip","which":"%s","tick":%s}', which, jlnum(tick)))
end
-- the interval a track is written in (none: automatic); false when that's no interval
function SR.set_transposition(track, semis, steps)
  return track_write(track, string.format('{"op":"transposition","semis":%s,"steps":%s}', jlnum(semis), jlnum(steps)))
end
-- the hairpin starting at tick written as text (on) or as a wedge
function SR.set_text_pin(track, tick, on)
  return track_write(track, string.format('{"op":"text_pin","tick":%s,"on":%s,"hands":[]}', jlnum(tick), on and "true" or "false"))
end
-- a staff's clef change at tick (none: taken out), an 8va (dir 1) or 8vb (-1) line from t1 to t2 (0: none
-- there); which: its list ("clefs", "ottava"; a grand staff's: "clefs_upper"...)
function SR.set_clef_change(track, which, tick, clef)
  return track_write(track, string.format('{"op":"clef_change","which":"%s","tick":%s,"clef":%s}', which, jlnum(tick), clef and jhex(clef) or "null"))
end
function SR.set_ottava(track, which, t1, t2, dir)
  return track_write(track, string.format('{"op":"ottava","which":"%s","t1":%s,"t2":%s,"dir":%d}', which, jlnum(t1), jlnum(t2), dir))
end
-- a staff's syllable at tick (text "" or none: none there), a hyphen or an extender after it
function SR.set_lyric(track, tick, text, hyphen, extend, verse)
  return track_write(track, string.format('{"op":"lyric","tick":%s,"text":%s,"hyphen":%s,"extend":%s,"verse":%d}', jlnum(tick), jhex(text or ""),
                                          hyphen and "true" or "false", extend and "true" or "false", verse or 1))
end
-- a marking moved up or down by hand: its key (deletes.rs's height_keys: "dyn:480:mf", "beam:0:1.2",
-- "stem:960:1") in a staff's list ("marks_dy"; a grand staff's: "marks_dy_upper"...), spaces down (none:
-- back where the score puts it)
function SR.set_mark_offset(track, which, key, spaces)
  return track_write(track, string.format('{"op":"mark_offset","which":"%s","key":%s,"spaces":%s}', which, jhex(key), spaces and jlnum(spaces) or "null"))
end
-- quarter notes per minute at QN position qn, as the tempo map has it
function SR.qpm_at(qn)
  return 60 / 4096 / (reaper.TimeMap2_QNToTime(0, qn + 1 / 4096) - reaper.TimeMap2_QNToTime(0, qn))
end

-- a take's notation lanes changed one event at a time, as an edit's Lua did (the core's edits change
-- them itself): SR.LN, with the switch and the profiles
local LV = setmetatable({}, { __index = LN })
SR.LN = LV
local function num(v) return v == nil and "-" or string.format("%.17g", tonumber(v) or 0) end
local function flag(v) return v and "1" or "0" end
-- a take's lanes, when they're on (else nil), and an edit's start and end for them
function LV.of(take)
  if not LN.enabled() then return nil end
  LN.give_profiles()
  return SR.lane_list(reaper.GetMediaItemTake_Track(take))
end
function LV.begin() reaper.ScoreCore_LanesBegin() end
function LV.finish(ok) return reaper.ScoreCore_LanesEnd(ok and 1 or 0) end
function LV.count(take, list) return reaper.ScoreCore_LanesCount(take, list) end
function LV.insert(take, list, sel, muted, ppq, msg, chan, m2, m3)
  return reaper.ScoreCore_LanesInsert(take, list, table.concat({ flag(sel), flag(muted), num(ppq), num(msg), num(chan or 0), num(m2), num(m3) }, " ")) == 1
end
function LV.delete(take, list, i) return reaper.ScoreCore_LanesDelete(take, list, i) == 1 end
function LV.set_shape(take, list, i, shape, tension)
  return reaper.ScoreCore_LanesSetShape(take, list, i, num(shape) .. " " .. num(tension or 0)) == 1
end
function LV.sort(take, list) reaper.ScoreCore_LanesSort(take, list) end
function LV.lane(take, list, cc, chan2) return PT.chunk(reaper.ScoreCore_LanesLane(take, list, cc, chan2 and 1 or 0), "ScoreCore_LanesLane") end
function LV.view(take, list) LN.give_profiles(); return PT.chunk(reaper.ScoreCore_LanesView(take, list), "ScoreCore_LanesView") end

-- a note's pitch as its records know it: a voice-2 note's (MIDI channel 2) is pitch + 128
function SR.kp(pitch, chan) return chan == 1 and pitch + 128 or pitch end
-- a take's written layer: records { s, p, len, vel, cuts } (ppq)
function SR.write_layer(take, entries)
  local parts = {}
  for i, e in ipairs(entries) do
    local cuts = {}
    for k, c in ipairs(e.cuts or {}) do cuts[k] = jlnum(c) end
    parts[i] = string.format("[%s,%s,%s,%s,[%s]]", jlnum(e.s), jlnum(e.p), jlnum(e.len), jlnum(e.vel), table.concat(cuts, ","))
  end
  if reaper.ScoreCore_LayerWrite(take, "[" .. table.concat(parts, ",") .. "]") ~= 1 then
    error("ScoreCore_LayerWrite: " .. tostring(reaper.ScoreCore_Error and reaper.ScoreCore_Error()), 0)
  end
end

return SR
