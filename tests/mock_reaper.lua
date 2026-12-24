-- Minimal fake REAPER, with the window's side of the Score Editor's extension, for running the editor outside REAPER
-- (tests/editor.lua). gfx: the window as a test sets it (its size, the mouse).
-- Project: 120 bpm, 4/4, changed by tempo/time-signature markers (MOCK.markers). Tracks are given as { name, parent = index|nil, items = {
-- { pos = seconds, len = seconds, notes = { {ppq_s, ppq_e, pitch, sel} } } } } (960 ppq / quarter).
local MOCK = { calls = {}, strings = {}, drawn = {}, frames = 0, chars = {}, deferred = nil, atexit = nil,
              ext = {} }

-- tempo / time-signature map: MOCK.markers = { { time = seconds, bpm = (quarter notes per minute), num =, den = } },
-- sorted by time, anchored in seconds like REAPER's; num = 0 is a tempo-only marker. No markers: 120 bpm, 4/4.
-- MOCK.markers may also be given with qn = instead of time = (converted on first use).
MOCK.markers = {}
-- A marker with lin = true changes the tempo gradually up to the next marker (linearly in time
-- here; the editor doesn't depend on the curve, it asks the time map where each beat falls).
local function seg_qn(sg, t)                 -- QN at time t inside segment sg
  local dt = t - sg.time
  if sg.t1 and sg.t1 > sg.time then
    return sg.qn + (sg.bpm * dt + (sg.b1 - sg.bpm) * dt * dt / (2 * (sg.t1 - sg.time))) / 60
  end
  return sg.qn + dt * sg.bpm / 60
end
local function seg_time(sg, q)               -- time of QN q inside segment sg
  local dq = (q - sg.qn) * 60
  if sg.t1 and sg.t1 > sg.time then
    local k = (sg.b1 - sg.bpm) / (2 * (sg.t1 - sg.time))
    -- (this way round, a change between two tempos nearly the same loses no digits)
    return sg.time + 2 * dq / (sg.bpm + math.sqrt(math.max(0, sg.bpm * sg.bpm + 4 * k * dq)))
  end
  return sg.time + dq / sg.bpm
end
local function segments()
  local segs = { { qn = 0, time = 0, bpm = 120 } }
  for _, m in ipairs(MOCK.markers) do
    local last = segs[#segs]
    if not m.time then m.time = seg_time(last, m.qn) end
    if last.lin and m.time > last.time then last.t1, last.b1 = m.time, m.bpm end
    local qn = seg_qn(last, m.time)
    m.qn = qn
    if math.abs(m.time - last.time) < 1e-12 then last.bpm, last.lin, last.t1, last.b1 = m.bpm, m.lin, nil, nil
    else segs[#segs + 1] = { qn = qn, time = m.time, bpm = m.bpm, lin = m.lin } end
  end
  return segs
end
local function qn_of_time(t)                 -- (before 0: at the first tempo, as REAPER's)
  local segs = segments()
  local seg = segs[1]
  for _, sg in ipairs(segs) do if sg.time <= t + 1e-12 then seg = sg end end
  return seg_qn(seg, t)
end
local function time_of_qn(q)
  local segs = segments()
  local seg = segs[1]
  for _, sg in ipairs(segs) do if sg.qn <= q + 1e-12 then seg = sg end end
  return seg_time(seg, q)
end
local function tempo_at(q)
  local segs, seg = segments(), nil
  for _, sg in ipairs(segs) do if sg.qn <= q + 1e-12 then seg = sg end end
  if seg.t1 and seg.t1 > seg.time then
    return seg.bpm + (seg.b1 - seg.bpm) * (seg_time(seg, q) - seg.time) / (seg.t1 - seg.time)
  end
  return seg.bpm
end
-- measures 0..upto: { qs, qe, num, den }; time signatures apply from the measure they start
local function measure_list(upto)
  segments()
  local out, qn, num, den = {}, 0, 4, 4
  for i = 0, upto do
    for _, m in ipairs(MOCK.markers) do
      if (m.num or 0) > 0 and math.abs(m.qn - qn) < 1e-9 then num, den = m.num, m.den end
    end
    local len = num * 4 / den
    out[i] = { qs = qn, qe = qn + len, num = num, den = den }
    qn = qn + len
  end
  return out
end

reaper = {}

-- Folders as in REAPER: I_FOLDERDEPTH 1 opens a folder, -n closes n levels (tracks are given with
-- parent = index for convenience, converted here); parents are worked out from the depths.
function MOCK.setup(tracks, selected)
  MOCK.tracks = tracks
  MOCK.selected = selected or {}
  for i, tr in ipairs(tracks) do
    tr.index = i
    tr.guid = "{guid-" .. i .. "}"
    tr.ext = {}
    tr.I_FOLDERDEPTH = 0
    for _, it in ipairs(tr.items or {}) do it.track = tr; it.take = { item = it } end
  end
  local function ancestor(i, f)             -- is track f an ancestor of track i (by parent indices)?
    local p = tracks[i].parent
    while p do if p == f then return true end p = tracks[p].parent end
    return false
  end
  for f = 1, #tracks do
    local last
    for i = f + 1, #tracks do if ancestor(i, f) then last = i end end
    if last then
      tracks[f].I_FOLDERDEPTH = tracks[f].I_FOLDERDEPTH + 1
      tracks[last].I_FOLDERDEPTH = tracks[last].I_FOLDERDEPTH - 1
    end
  end
  MOCK.guids = #tracks
  MOCK.undo_base = MOCK.rec_state()           -- (what Undo goes back to before the first undo point)
end
local function parents()
  local out, stack = {}, {}
  for _, tr in ipairs(MOCK.tracks) do
    out[tr] = stack[#stack]
    local d = tr.I_FOLDERDEPTH or 0
    if d >= 1 then stack[#stack + 1] = tr
    else for _ = 1, -d do stack[#stack] = nil end end
  end
  return out
end
function reaper.InsertTrackAtIndex(idx)
  MOCK.guids = (MOCK.guids or #MOCK.tracks) + 1
  table.insert(MOCK.tracks, idx + 1, { name = "", items = {}, ext = {}, I_FOLDERDEPTH = 0, guid = "{guid-" .. MOCK.guids .. "}" })
  for i, tr in ipairs(MOCK.tracks) do tr.index = i end
  MOCK.state_count = (MOCK.state_count or 1) + 1
end
function reaper.SetMediaTrackInfo_Value(tr, key, v) tr[key] = v; MOCK.state_count = (MOCK.state_count or 1) + 1; return true end
function reaper.CreateTrackSend(src, dest)
  src.sends = src.sends or {}
  src.sends[#src.sends + 1] = { dest = dest }
  return #src.sends - 1
end
function reaper.SetTrackSendInfo_Value(tr, cat, idx, key, v) tr.sends[idx + 1][key] = v; return true end
function reaper.TrackList_AdjustWindows() end
function reaper.UpdateArrange() end
-- the raw events of a take as REAPER hands them over: per event an int32 offset from the previous
-- one, a flags byte (1 selected; a CC's shape in the high bits) and the message with an int32
-- length, ending with an all-notes-off (CC123) at the end of the source. Notes are paired in order
-- per pitch when the buffer is set (a stray note-off is dropped, a note-on without one is kept to
-- the end of the source), as REAPER does.
function reaper.MIDI_GetAllEvts(take)
  local it, evs = take.item, {}
  for _, n in ipairs(it.notes or {}) do
    evs[#evs + 1] = { t = n[1], flag = n[4] and 1 or 0, msg = string.char(0x90 | (n[6] or 0), n[3], n[5] or 100), off = false }
    evs[#evs + 1] = { t = n[2], flag = n[4] and 1 or 0, msg = string.char(0x80 | (n[6] or 0), n[3], 0), off = true }
  end
  for _, c in ipairs(it.ccs or {}) do
    -- (a CC-type event: a controller, or a program change, c[6] = 0xC0: two bytes)
    local msg = c[6] == 0xC0 and string.char(0xC0 | (c[5] or 0), c[2]) or string.char(0xB0 | (c[5] or 0), c[2], c[3])
    evs[#evs + 1] = { t = c[1], flag = (c[4] or 0) << 4, msg = msg, off = false }
  end
  for _, r in ipairs(it.raw_extra or {}) do evs[#evs + 1] = r end      -- (strays a test plants)
  for i, ev in ipairs(evs) do ev.n = i end
  table.sort(evs, function(a, b) if a.t ~= b.t then return a.t < b.t end if a.off ~= b.off then return a.off end return a.n < b.n end)
  local parts, last = {}, 0
  for _, ev in ipairs(evs) do parts[#parts + 1] = string.pack("<i4Bs4", math.floor(ev.t + 0.5) - last, ev.flag, ev.msg); last = math.floor(ev.t + 0.5) end
  local stop = math.max(last, math.floor((it.len or 0) * 2 * 960 + 0.5))
  parts[#parts + 1] = string.pack("<i4Bs4", stop - last, 0, string.char(0xB0, 123, 0))
  return true, table.concat(parts)
end
function reaper.MIDI_SetAllEvts(take, buf)
  local it = take.item
  local notes, ccs, open = {}, {}, {}
  local pos, t, stop = 1, 0, 0
  while pos + 8 <= #buf do
    local offs, flag, msg, np = string.unpack("<i4Bs4", buf, pos)
    pos, t = np, t + offs
    local st, d1, d2 = msg:byte(1), msg:byte(2), msg:byte(3)
    if st & 0xF0 == 0x90 and d2 > 0 then
      local k = (st & 0x0F) * 128 + d1
      open[k] = open[k] or {}
      table.insert(open[k], { t, flag & 1 == 1, d2 })
    elseif st & 0xF0 == 0x80 or (st & 0xF0 == 0x90 and d2 == 0) then
      local k = (st & 0x0F) * 128 + d1
      local o = open[k] and table.remove(open[k], 1)
      if o then notes[#notes + 1] = { o[1], t, d1, o[2], o[3], st & 0x0F } end
    elseif st & 0xF0 == 0xB0 and not (d1 == 123 and pos > #buf) then
      ccs[#ccs + 1] = { t, d1, d2, flag >> 4, st & 0x0F }
    elseif st & 0xF0 == 0xC0 then
      ccs[#ccs + 1] = { t, d1, 0, 0, st & 0x0F, 0xC0 }
    end
    stop = t
  end
  for k, list in pairs(open) do for _, o in ipairs(list) do notes[#notes + 1] = { o[1], stop, k % 128, o[2], o[3], k // 128 } end end
  it.notes, it.ccs, it.raw_extra = notes, ccs, nil
  reaper.MIDI_Sort(take)
  return true
end

function reaper.GetExtState(sec, key)
  local v = MOCK.ext[sec .. "/" .. key]
  -- (the notation lanes read where a take has them: SCORE_LANES=1, tools/luaenv.py)
  -- (on by default in REAPER; here only with SCORE_LANES=1, so each run says which path it tests)
  if v == nil and sec == "ScoreEditor" and key == "notation_lanes" then v = MOCK_LANES and "1" or "0" end
  -- (SCORE_LINK=push...: the Link mode where a test sets none, tools/luaenv.py)
  if (v == nil or v == "") and sec == "ScoreEditor" and key == "link" and MOCK_LINK then v = MOCK_LINK end
  return v or ""
end
MOCK.projext = {}
function reaper.GetProjExtState(_, sec, key)
  local v = MOCK.projext[sec .. "/" .. key] or ""
  -- (SCORE_LINK=push...: the Link mode where a test sets none, tools/luaenv.py)
  if v == "" and sec == "ScoreEditor" and key == "link" and MOCK_LINK then v = MOCK_LINK end
  return #v, v
end
function reaper.SetProjExtState(_, sec, key, v) MOCK.projext[sec .. "/" .. key] = v; MOCK.state_count = (MOCK.state_count or 1) + 1 end
function reaper.MarkProjectDirty() MOCK.dirty = (MOCK.dirty or 0) + 1 end
-- (MOCK.persisted: the settings kept across sessions, REAPER's persist)
function reaper.SetExtState(sec, key, v, persist)
  MOCK.ext[sec .. "/" .. key] = v
  if persist then MOCK.persisted = MOCK.persisted or {}; MOCK.persisted[sec .. "/" .. key] = v end
end
function reaper.GetProjectStateChangeCount() return MOCK.state_count or 1 end
function reaper.GetTrackGUID(tr) return tr.guid or ("{guid-" .. tr.index .. "}") end
-- MOCK.editor_take: the take open in the MIDI editor (nil: none)
function reaper.MIDIEditor_GetActive() return MOCK.editor_take and "editor" or nil end
function reaper.MIDIEditor_GetTake() return MOCK.editor_take end
function reaper.ValidatePtr(p) return p ~= nil end
function reaper.GetMediaItemTake_Track(take) return take.item.track end
function reaper.GetMediaItemTakeInfo_Value(take, key)
  if key == "D_STARTOFFS" then                   -- (seconds: item.soffs is in QN)
    local q = qn_of_time(take.item.pos)
    return time_of_qn(q) - time_of_qn(q - (take.item.soffs or 0))
  end
  return take[key] or (key == "D_PLAYRATE" and 1 or 0)
end
function reaper.SetMediaItemTakeInfo_Value(take, key, v)
  if key == "D_STARTOFFS" then take.item.soffs = qn_of_time(take.item.pos) - qn_of_time(take.item.pos - v)
  else take[key] = v end
  return true
end
function reaper.CountTracks() return #MOCK.tracks end
function reaper.GetTrack(_, i) return MOCK.tracks[i + 1] end
function reaper.GetParentTrack(tr) return parents()[tr] end
function reaper.GetMediaTrackInfo_Value(tr, key)
  if key == "IP_TRACKNUMBER" then return tr.index end
  if key == "B_MAINSEND" and tr[key] == nil then return 1 end
  return tr[key] or 0
end
function reaper.CountTrackMediaItems(tr) return #(tr.items or {}) end
function reaper.GetTrackMediaItem(tr, i) return tr.items[i + 1] end
function reaper.GetActiveTake(item) return item.take end
function reaper.TakeIsMIDI() return true end
function reaper.GetMediaItemInfo_Value(item, key)
  if key == "D_POSITION" then return item.pos elseif key == "D_LENGTH" then return item.len end
  if key == "B_LOOPSRC" then return item.loop or 0 end
  if key == "B_MUTE" then return item.mute or 0 end
  return 0
end
function reaper.TimeMap2_timeToQN(_, t) return qn_of_time(t) end
function reaper.TimeMap2_QNToTime(_, q) return time_of_qn(q) end
function reaper.MIDI_CountEvts(take) return 1, #take.item.notes, #(take.item.ccs or {}), 0 end
-- item.ccs = { {ppq, cc, value, shape, chan} }
function reaper.MIDI_GetCC(take, i)
  local c = take.item.ccs[i + 1]
  return true, false, false, c[1], c[6] or 0xB0, c[5] or 0, c[2], c[3]
end
function reaper.MIDI_GetCCShape(take, i) return true, take.item.ccs[i + 1][4] or 0, 0 end
function reaper.MIDI_SetCC(take, i, sel, muted, ppq, chanmsg, chan, msg2, msg3)
  local c = take.item.ccs[i + 1]
  if not c then return false end
  if ppq then c[1] = ppq end
  if msg2 then c[2] = msg2 end
  if msg3 then c[3] = msg3 end
  if chan then c[5] = chan end
  return true
end
-- a hash of the take's events (notes with their selection, CCs)
function reaper.MIDI_GetHash(take)
  local parts = {}
  for _, n in ipairs(take.item.notes or {}) do parts[#parts + 1] = table.concat({ n[1], n[2], n[3], n[4] and 1 or 0, n[6] or 0 }, ":") end
  for _, c in ipairs(take.item.ccs or {}) do parts[#parts + 1] = table.concat({ c[1], c[2], c[3], c[4] or 0, c[5] or 0 }, ":") end
  return true, table.concat(parts, ";")
end
-- editing APIs over the same data (item.notes = { {s, e, pitch, sel} }, item.ccs = { {ppq, cc, value, shape} })
MOCK.undo = {}
local function bump() MOCK.state_count = (MOCK.state_count or 1) + 1 end
function reaper.MIDI_EnumSelNotes(take, idx)
  for i = idx + 2, #take.item.notes do if take.item.notes[i][4] then return i - 1 end end
  return -1
end
function reaper.MIDI_SelectAll(take, sel) for _, n in ipairs(take.item.notes) do n[4] = sel end end
function reaper.MIDI_SetNote(take, i, sel, muted, s, e, chan, pitch, vel, nosort)
  local n = take.item.notes[i + 1]
  if not n then return false end                -- (REAPER: false where there's no note)
  if sel ~= nil then n[4] = sel end
  if s then n[1] = s end
  if e then n[2] = e end
  if pitch then n[3] = pitch end
  if vel then n[5] = vel end
  if chan then n[6] = chan end
  return true
end
function reaper.MIDI_DeleteNote(take, i) table.remove(take.item.notes, i + 1); return true end
function reaper.MIDI_Sort(take)
  table.sort(take.item.notes, function(a, b) if a[1] ~= b[1] then return a[1] < b[1] end return a[3] < b[3] end)
  table.sort(take.item.ccs or {}, function(a, b) return a[1] < b[1] end)
  bump()
end
function reaper.MIDI_InsertNote(take, sel, muted, s, e, chan, pitch, vel, nosort)
  table.insert(take.item.notes, { s, e, pitch, sel, vel, chan or 0 })
  if not nosort then reaper.MIDI_Sort(take) end
  return true
end
function reaper.MIDI_InsertCC(take, sel, muted, ppq, chanmsg, chan, num, val)
  take.item.ccs = take.item.ccs or {}
  table.insert(take.item.ccs, { ppq, num, val, 0, chan or 0 })
  return true
end
function reaper.MIDI_DeleteCC(take, i) table.remove(take.item.ccs, i + 1); return true end
function reaper.MIDI_SetCCShape(take, i, shape) take.item.ccs[i + 1][4] = shape; return true end
-- item.soffs: the take's start offset, QN (D_STARTOFFS: its MIDI begins that much before the item)
local function ppq0_qn(item) return qn_of_time(item.pos) - (item.soffs or 0) end
function reaper.MIDI_GetPPQPosFromProjQN(take, qn) return (qn - ppq0_qn(take.item)) * 960 end
function reaper.GetMediaItemTake_Item(take) return take.item end
-- As REAPER 7.86 does it (seen in the user's project, 2026-12-01): the item's MIDI then begins on
-- the tick at or before qs, its events at the PPQ they had, and the take's start offset makes up
-- the rest. qs a hair under a whole beat (TimeMap2_timeToQN of an item on a tempo change:
-- 7.99999999999937) puts the MIDI a tick early: a start offset of a tick, every event a tick earlier.
function reaper.MIDI_SetItemExtents(item, qs, qe)
  local first = math.floor(qs * 960) / 960
  item.soffs = qs - first
  item.pos = time_of_qn(qs); item.len = time_of_qn(qe) - time_of_qn(qs)
  return true
end
function reaper.TimeMap_QNToMeasures(_, qn)
  segments()                                  -- (measure_list's walk, stopping at qn's measure)
  local i, q, num, den = 0, 0, 4, 4
  while true do
    for _, m in ipairs(MOCK.markers) do
      if (m.num or 0) > 0 and math.abs(m.qn - q) < 1e-9 then num, den = m.num, m.den end
    end
    local qe = q + num * 4 / den
    if qn < qe - 1e-9 then return i + 1, q, qe end
    i, q = i + 1, qe
  end
end
function reaper.SetMediaItemInfo_Value(item, key, v)
  if key == "D_POSITION" then item.pos = v elseif key == "D_LENGTH" then item.len = v
  elseif key == "B_LOOPSRC" then item.loop = v end
  return true
end
function reaper.CountSelectedMediaItems() return #(MOCK.selected_items or {}) end
function reaper.GetSelectedMediaItem(_, i) return (MOCK.selected_items or {})[i + 1] end
function reaper.CountTempoTimeSigMarkers() return #MOCK.markers end
function reaper.GetTempoTimeSigMarker(_, idx)
  segments()
  local m = MOCK.markers[idx + 1]
  if not m then return false end
  local meas, qs = reaper.TimeMap_QNToMeasures(0, m.qn)
  return true, m.time, meas - 1, m.qn - qs, m.bpm, m.num, m.den, m.lin or false
end
function reaper.SetTempoTimeSigMarker(_, idx, timepos, measurepos, beatpos, bpm, num, den, lin)
  local time = timepos
  if not (timepos and timepos >= 0) then time = time_of_qn(measure_list(measurepos)[measurepos].qs + (beatpos or 0)) end
  local m = { time = time, bpm = bpm, num = num or 0, den = den or 0, lin = lin or nil }
  if idx >= 0 then MOCK.markers[idx + 1] = m else table.insert(MOCK.markers, m) end
  table.sort(MOCK.markers, function(a, b) return a.time < b.time end)
  segments()
  bump()
  return true
end
function reaper.DeleteTempoTimeSigMarker(_, idx) table.remove(MOCK.markers, idx + 1); bump(); return true end
function reaper.FindTempoTimeSigMarker(_, t)
  local found = -1
  for i, m in ipairs(MOCK.markers) do if m.time <= t then found = i - 1 end end
  return found
end
function reaper.TimeMap_GetTimeSigAtTime(_, t)
  local q = qn_of_time(t)
  local _, qs = reaper.TimeMap_QNToMeasures(0, q)
  local i = reaper.TimeMap_QNToMeasures(0, q) - 1
  local ms = measure_list(i)[i]
  return ms.num, ms.den, tempo_at(q)
end
function reaper.Master_GetTempo() return 120 end
function reaper.GetSetTempoTimeSigMarkerFlag(_, idx, flag, set)
  local m = MOCK.markers[idx + 1]
  if set then m.flag = flag; return flag end
  return m.flag or ((m.num or 0) > 0 and 1 or 0)
end
-- a file chosen: MOCK.user_file (nil: cancelled)
function reaper.GetUserFileNameForRead() return MOCK.user_file ~= nil, MOCK.user_file or "" end
-- dialogs: MOCK.user_input = "csv" answers GetUserInputs (nil = cancel); MB is recorded
function reaper.GetUserInputs(title, n, captions, defaults)
  MOCK.last_input = { title = title, captions = captions, defaults = defaults }
  if MOCK.user_input then return true, MOCK.user_input end
  return false, defaults
end
function reaper.MB(msg) MOCK.last_mb = msg; return MOCK.mb_answer or 1 end   -- (MOCK.mb_answer: 6 Yes, 7 No...)
function reaper.GetProjectPath() return MOCK.project_path or "/tmp" end
-- REAPER's resource folder: MOCK.resource_path (a test's own folder), else none to be found. Its
-- folders are made and listed by MOCK.fs (the test's: { mkdir = fn(path), list = fn(path) -> names })
function reaper.GetResourcePath() return MOCK.resource_path or "/nonexistent/ScoreEditorMock" end
function reaper.RecursiveCreateDirectory(path)
  if not (MOCK.resource_path and MOCK.fs) then return 0 end
  MOCK.fs.mkdir(path)
  return 1
end
function reaper.EnumerateFiles(path, i)
  local list = MOCK.fs and MOCK.fs.list(path)
  return list and list[i + 1]
end
function reaper.EnumProjects() return "proj", (MOCK.project_path or "/tmp") .. "/Song.RPP" end
function reaper.Undo_OnStateChangeEx(name, flags) MOCK.undo = MOCK.undo or {}; table.insert(MOCK.undo, name); MOCK.undo_point(flags) end
-- Undo and redo of the tracks' record arm, monitoring, input and solo (their REC and MUTESOLO lines
-- in the project, so in every undo point that keeps the tracks' settings: flags 1, or -1).
-- MOCK.undo_states[i]: what undo point i kept ({ [track] = { I_RECARM =, I_RECMON =, I_RECINPUT =,
-- I_SOLO = } }, false: not the tracks), [0] the project as set up; MOCK.undo_pos: the point the
-- project is at. Undo (40029) and Redo (40030) put the tracks as the point before / after kept them
-- (the latest that kept them). The notes aren't undone here.
local KEPT = { "I_RECARM", "I_RECMON", "I_RECINPUT", "I_SOLO" }
function MOCK.rec_state()
  local s = {}
  local tracks = {table.unpack(MOCK.tracks or {})}
  if MOCK.master then tracks[#tracks+1] = MOCK.master end
  for _, tr in ipairs(tracks) do
    s[tr] = {ext={}}
    for k,v in pairs(tr.ext or {}) do s[tr].ext[k] = v end
    for _, k in ipairs(KEPT) do s[tr][k] = tr[k] or 0 end
  end
  return s
end
function MOCK.undo_point(flags)
  MOCK.undo_states = MOCK.undo_states or { [0] = MOCK.undo_base or {} }
  MOCK.undo_pos = (MOCK.undo_pos or 0) + 1
  for i = #MOCK.undo_states, MOCK.undo_pos, -1 do MOCK.undo_states[i] = nil end   -- (the redo steps gone)
  MOCK.undo_states[MOCK.undo_pos] = (flags == nil or flags == -1 or flags & 1 == 1) and MOCK.rec_state() or false
end
local function undo_to(pos)
  -- (as REAPER: the tracks' settings are put back only if a point undone or redone kept them)
  local from = MOCK.undo_pos or 0
  MOCK.undo_pos = pos
  local crossed = false
  for k = math.min(from, pos) + 1, math.max(from, pos) do if MOCK.undo_states[k] then crossed = true end end
  if crossed then
    local i = pos
    while i > 0 and not MOCK.undo_states[i] do i = i - 1 end
    for tr, v in pairs(MOCK.undo_states[i] or {}) do
      for k, x in pairs(v) do
        if k == "ext" then tr.ext = {}; for name, value in pairs(x) do tr.ext[name] = value end
        else tr[k] = x end
      end
    end
  end
  bump()
end
function reaper.GetMasterTrack()
  MOCK.master = MOCK.master or {ext={}, name="MASTER"}
  return MOCK.master
end
function reaper.GetMainHwnd() return "main" end
function reaper.SectionFromUniqueID(id) return { id = id } end
function reaper.CountActionShortcuts() return MOCK.shortcut and 1 or 0 end
function reaper.GetActionShortcutDesc() return true, MOCK.shortcut or "" end
function reaper.DoActionShortcutDialog(_, _, cmd) MOCK.shortcut_dialog = cmd; return true end
function reaper.UpdateTimeline() end
function reaper.CreateNewMIDIItemInProj(tr, t0, t1)
  local it = { pos = t0, len = t1 - t0, notes = {}, ccs = {}, track = tr, loop = 1 }   -- (looped: REAPER's default)
  it.take = { item = it }
  tr.items = tr.items or {}
  table.insert(tr.items, it)
  return it
end
function reaper.Undo_BeginBlock2()
  MOCK.undo_open = true
  if (MOCK.undo_pos or 0)==0 and MOCK.master then
    local base=MOCK.undo_states and MOCK.undo_states[0] or MOCK.undo_base
    if base then base[MOCK.master]=MOCK.rec_state()[MOCK.master] end
  end
end
-- MOCK.undo_flags: each undo point's flags (what REAPER would store: -1 everything, 2 the FX states)
function reaper.Undo_EndBlock2(_, name, flags)
  MOCK.undo[#MOCK.undo + 1] = name; MOCK.undo_open = false
  MOCK.undo_flags = MOCK.undo_flags or {}; MOCK.undo_flags[#MOCK.undo_flags + 1] = flags
  MOCK.undo_point(flags)
  bump()
end

-- track.fx = { { ident = "...", params = { [index] = value } } }
function reaper.TrackFX_GetCount(tr) return #(tr.fx or {}) end
function reaper.TrackFX_GetInstrument(tr) return tr.instrument or -1 end
function reaper.TrackFX_GetNamedConfigParm(tr, fx, parm)
  if parm == "fx_ident" then return true, tr.fx[fx + 1].ident end
  return false, ""
end
function reaper.TrackFX_GetFXName(tr, fx) return true, tr.fx[fx + 1].ident end
function reaper.TrackFX_GetParam(tr, fx, p) return (tr.fx[fx + 1].params or {})[p] or 0, 0, 1 end
function reaper.MIDI_GetNote(take, i)
  local n = take.item.notes[i + 1]
  if not n then return false, false, false, 0, 0, 0, 0, 0 end   -- (REAPER: false where there's no note)
  return true, n[4] or false, n[7] or false, n[1], n[2], n[6] or 0, n[3], n[5] or 100   -- (n[7]: muted, a test's own)
end
function reaper.MIDI_GetProjQNFromPPQPos(take, ppq) return ppq0_qn(take.item) + ppq / 960 end
function reaper.GetTrackName(tr) return true, tr.name end
-- MOCK.message: the text of the last message box (MOCK.messages: all of them)
function reaper.ShowMessageBox(msg, title) MOCK.message = msg; MOCK.messages = MOCK.messages or {}; table.insert(MOCK.messages, msg); return 1 end
function reaper.GetSetMediaItemTakeInfo_String(take, key, value, set)
  if key == "GUID" then                       -- (a take's own, made when first asked for)
    if set then take.guid = value end
    if not take.guid then MOCK.take_guids = (MOCK.take_guids or 0) + 1; take.guid = string.format("{take-%d}", MOCK.take_guids) end
    return true, take.guid
  end
  take.ext = take.ext or {}
  if set then take.ext[key] = value; MOCK.state_count = (MOCK.state_count or 1) + 1; return true, value end
  return take.ext[key] ~= nil, take.ext[key] or ""
end
function reaper.GetSetMediaTrackInfo_String(tr, key, value, set)
  if key == "GUID" and not set then return true, reaper.GetTrackGUID(tr) end
  if key == "P_NAME" then
    if set then tr.name = value; MOCK.state_count = (MOCK.state_count or 1) + 1 end
    return true, tr.name
  end
  if set then tr.ext[key] = value; MOCK.state_count = (MOCK.state_count or 1) + 1; return true, value end
  return (tr.ext[key] ~= nil), tr.ext[key] or ""
end
function reaper.TimeMap_GetMeasureInfo(_, m)
  local ms = measure_list(m)[m]
  return time_of_qn(ms.qs), ms.qs, ms.qe, ms.num, ms.den, tempo_at(ms.qs)
end
function reaper.GetCursorPosition() return MOCK.cursor or 0 end
function reaper.SetEditCurPos(t, _, play) MOCK.cursor = t; if play and MOCK.playing then MOCK.play_pos = t end end
function reaper.GetPlayState() return MOCK.playing and 1 or 0 end
function reaper.GetPlayPosition() return MOCK.play_pos or 0 end
function reaper.time_precise() return MOCK.frames * 0.03 end
-- MIDI input history (MIDI_GetRecentInputEvent): MOCK.midi_in, oldest first, { seq, msg, at = when it
-- came in (time_precise) }; MOCK.play(pitch, at) adds a note-on played at `at` (default: now)
-- MOCK.stuffed: MIDI sent to the virtual keyboard (StuffMIDIMessage), { mode, b1, b2, b3, at = time_precise(),
-- to = the tracks it reached (their numbers: armed, monitoring and with a MIDI input, as in REAPER) }
function reaper.StuffMIDIMessage(mode, a, b, c)
  MOCK.stuffed = MOCK.stuffed or {}
  local to = {}
  for i, tr in ipairs(MOCK.tracks or {}) do
    if (tr.I_RECARM or 0) == 1 and (tr.I_RECMON or 0) >= 1 and (tr.I_RECINPUT or 0) >= 4096 then to[#to + 1] = i end
  end
  table.insert(MOCK.stuffed, { mode, a, b, c, at = reaper.time_precise(), to = to })
end
function reaper.GetAudioDeviceInfo(attr) if attr == "SRATE" then return true, "48000" end return false, "" end
function reaper.MIDI_GetRecentInputEvent(idx)
  local list = MOCK.midi_in or {}
  local e = list[#list - idx]
  if not e then return 0, "", 0, 0 end
  return e.seq, e.msg, math.floor((e.at - reaper.time_precise()) * 48000 + 0.5), 0
end
function MOCK.play(pitch, at, vel)
  MOCK.midi_in = MOCK.midi_in or {}
  MOCK.midi_seq = (MOCK.midi_seq or 100) + 1
  table.insert(MOCK.midi_in, { seq = MOCK.midi_seq, msg = string.char(0x90, pitch, vel or 90), at = at or reaper.time_precise() })
end
-- The editor's dialogs are its own, in the view (opened by the core for the act that asks: asks.rs).
-- Unless a test drives them itself (ExtState port_view_dialogs "1", as tests/test_view_dialogs.py
-- does), they're answered here as GetUserInputs was, at once: MOCK.user_input's values typed into its
-- fields (parted by "|") and OK pressed, its problem then shown in it as a user would see it;
-- none: Cancel. MOCK.last_input: { title, captions, defaults } as GetUserInputs had them. (tests/editor.lua calls it
-- when what it asked opened one.)
function MOCK.answer_dialog(PV, st)
  if MOCK.ext["ScoreEditor/port_view_dialogs"] == "1" then return end
  local d, dialog = st.dialog, require("score.editor").dialog
  local captions, defaults = {}, {}
  for k, f in ipairs(d.fields) do captions[k], defaults[k] = f.label, f.text end
  MOCK.last_input = { title = d.title, captions = table.concat(captions, ","), defaults = table.concat(defaults, "|") }
  if MOCK.user_input == nil then dialog({ op = "close" }) return end
  local got, rest = {}, MOCK.user_input
  for _ = 1, #d.fields - 1 do
    local a, b = rest:find("|", 1, true)
    if not a then break end
    got[#got + 1], rest = rest:sub(1, a - 1), rest:sub(b + 1)
  end
  got[#got + 1] = rest
  local values = {}
  for k = 1, #d.fields do values[k] = PV.hex(got[k] or "") end
  dialog({ op = "fill", values = values })     -- (the dialog's state the core's: its fields filled there)
  PV.key(13)
end
-- What the native view shows (MOCK.nv: its scene's lines placed on the pages, the overlay over
-- them, the overlay's window part), as gfx's records at the window's pixels: added to MOCK.ops at
-- the end of a recorded frame, so a test reads the score drawn by the core as gfx's drawing (as
-- it read the Lua engine's, deleted 2026-12-13). A glyph as the fake gfx records the
-- font's text: its size the em, its cell's top (the ascent above the baseline) at y.
local NV_METRICS = { ["Leland"] = { 2.012, 2.012 }, ["Leland Text"] = { 0.8, 0.381 }, ["Arial"] = { 0.9053, 0.2119 },
                     ["Times New Roman"] = { 0.8911, 0.2163 } }
local function unhex(h) return (h:gsub("..", function(c) return string.char(tonumber(c, 16)) end)) end
function MOCK.nv_ops()
  local nv = MOCK.nv
  if not (nv and nv.attached and nv.rect and nv.view) then return {} end
  local out, color = {}, { 0, 0, 0, 1 }
  local scene = nv.rect[3] > 0 and nv.rect[4] > 0 and nv.scene or nil   -- (none: the window's drawing alone)
  local g = { (scene or "G 0 210 297 24 20 1"):match("^G (%S+) (%S+) (%S+) (%S+) (%S+) (%S+)") }
  local count, pw, gap, pad, space = tonumber(g[1]), tonumber(g[2]), tonumber(g[4]), tonumber(g[5]), tonumber(g[6])
  local rx, ry, rw = nv.rect[1], nv.rect[2], nv.rect[3]
  local vx, vy, sp = nv.view[1], nv.view[2], nv.view[3]
  local k = sp / space                                    -- (pixels a mm)
  local pagew = pw * k
  local roww = count * pagew + math.max(0, count - 1) * gap
  local left, top = rx + math.max(pad, (rw - roww) / 2) - vx, ry + pad - vy
  -- (the score's drawing is cut to the view's rect, as the view's own window is, and to a line's
  -- clips, K x y w h ... U: a rect cut to it, anything else left out when its place is outside it;
  -- the overlay is left whole, a box partly out of view read as a box)
  local view_clip = { nv.rect[1], nv.rect[2], nv.rect[1] + nv.rect[3], nv.rect[2] + nv.rect[4] }
  local function emit(text, ox, oy, kk, clip0)            -- (ox, oy: where its 0, 0 is; kk: pixels a unit)
    local clips = { clip0 }
    local function inside(x, y)
      local c = clips[#clips]
      return not c or (x >= c[1] - 0.5 and x <= c[3] + 0.5 and y >= c[2] - 0.5 and y <= c[4] + 0.5)
    end
    for l in (text or ""):gmatch("[^\n]+") do
      local t = {}
      for w in l:gmatch("%S+") do t[#t + 1] = w end
      local op, n = t[1], function(i) return tonumber(t[i]) end
      local X, Y = function(v) return ox + v * kk end, function(v) return oy + v * kk end
      local before = #out
      if op == "C" then color = { n(2), n(3), n(4), n(5) }
      elseif op == "P" then local i = n(2); ox, oy, kk = left + (i - 1) * (pagew + gap), top, k; clips = { clip0 }
      elseif op == "W" then ox, oy, kk = 0, 0, 1; clips = {}              -- (the window's pixels: above.rs)
      elseif op == "K" then
        local c, x1, y1 = clips[#clips], X(n(2)), Y(n(3))
        local x2, y2 = x1 + n(4) * kk, y1 + n(5) * kk
        if c then x1, y1, x2, y2 = math.max(x1, c[1]), math.max(y1, c[2]), math.min(x2, c[3]), math.min(y2, c[4]) end
        clips[#clips + 1] = { x1, y1, x2, y2 }
      elseif op == "U" then if #clips > (clip0 and 1 or 0) then clips[#clips] = nil end
      elseif op == "R" then
        local x, y, w, h = X(n(2)), Y(n(3)), n(4) * kk, n(5) * kk
        local c = clips[#clips]
        if c then
          local x1, y1, x2, y2 = math.max(x, c[1]), math.max(y, c[2]), math.min(x + w, c[3]), math.min(y + h, c[4])
          if x2 > x1 and y2 > y1 then x, y, w, h = x1, y1, x2 - x1, y2 - y1 else x = nil end
        end
        if x then out[#out + 1] = { op = "rect", x = x, y = y, w = w, h = h, f = 1, c = color, dest = -1 } end
      elseif op == "L" then out[#out + 1] = { op = "line", x1 = X(n(2)), y1 = Y(n(3)), x2 = X(n(4)), y2 = Y(n(5)), c = color, dest = -1 }
      elseif op == "E" or op == "T" then
        local face = t[2]:gsub("_", " ")
        local size, x, y, s = n(3) * kk, X(n(6)), Y(n(7)), unhex(t[8] or "")
        if op == "E" then                                 -- (a glyph: its size its em, as the fake gfx records a font's)
          local m = NV_METRICS[face] or { 0.9, 0.22 }
          y = y - size * m[1]
        end
        out[#out + 1] = { op = "text", face = face, size = size, x = x, y = y, s = s, italic = t[5] == "1", c = color, dest = -1 }
      elseif op == "G" then
        local pts = {}
        for i = 3, #t, 2 do pts[#pts + 1] = X(tonumber(t[i])); pts[#pts + 1] = Y(tonumber(t[i + 1])) end
        -- (a stroke: a thin four-cornered shape, its two short sides under 3 px, as the line it
        -- strokes; the Lua drew those with gfx.line)
        local p = pts
        local function d(a, b) return math.sqrt((p[a] - p[b]) ^ 2 + (p[a + 1] - p[b + 1]) ^ 2) end
        if #p == 8 and d(1, 7) < 3 and d(3, 5) < 3 then
          out[#out + 1] = { op = "line", x1 = (p[1] + p[7]) / 2, y1 = (p[2] + p[8]) / 2, x2 = (p[3] + p[5]) / 2, y2 = (p[4] + p[6]) / 2,
                            c = color, dest = -1 }
        elseif #p >= 24 and (function()                   -- (round: every point as far from the middle, a filled circle)
          local cx, cy, n = 0, 0, #p // 2
          for j = 1, #p, 2 do cx, cy = cx + p[j] / n, cy + p[j + 1] / n end
          local r0 = math.sqrt((p[1] - cx) ^ 2 + (p[2] - cy) ^ 2)
          for j = 1, #p, 2 do if math.abs(math.sqrt((p[j] - cx) ^ 2 + (p[j + 1] - cy) ^ 2) - r0) > 0.6 then return false end end
          out[#out + 1] = { op = "circle", x = cx, y = cy, r = r0, f = 1, c = color, dest = -1 }
          return true
        end)() then
          -- (drawn above)
        elseif #p >= 12 and #p % 4 == 0 then
          -- (a curve's outline, its top edge then its bottom one back: the strip of four-cornered
          -- pieces gfx.triangle drew the Lua's slurs and ties with)
          local m = #p // 2                               -- (points per edge, times 2)
          for j = 1, m - 2, 2 do
            local b1, b2 = #p - j, #p - j - 2             -- (the bottom edge's points under top j, j + 2)
            out[#out + 1] = { op = "tri", pts = { p[j], p[j + 1], p[j + 2], p[j + 3], p[b2], p[b2 + 1], p[b1], p[b1 + 1] },
                              c = color, dest = -1 }
          end
        else
          out[#out + 1] = { op = "tri", pts = pts, c = color, dest = -1 }
        end
      end
      for j = #out, before + 1, -1 do                     -- (outside the clip: not shown)
        local o = out[j]
        local x, y
        if o.op == "text" then x, y = o.x + o.size * 0.25, o.y + (o.face == "Leland" and o.size * 2.012 or o.size * 0.5)
        elseif o.op == "line" then x, y = (o.x1 + o.x2) / 2, (o.y1 + o.y2) / 2
        elseif o.op == "circle" then x, y = o.x, o.y
        elseif o.op == "tri" then x, y = o.pts[1], o.pts[2] end
        if x and not inside(x, y) then table.remove(out, j) end
      end
    end
  end
  -- (the pages, as the view paints them: its paper colour, W r g b, the scene's page size)
  local ph = tonumber(g[3])
  scene = scene or ""
  local wr, wg, wb = scene:match("\nW (%S+) (%S+) (%S+)")
  for i = 1, count do
    out[#out + 1] = { op = "rect", x = left + (i - 1) * (pagew + gap), y = top, w = pagew, h = ph * k, f = 1,
                      c = { tonumber(wr) or 1, tonumber(wg) or 1, tonumber(wb) or 1, 1 }, dest = -1 }
  end
  local decor, in_page = {}, false                      -- (each page's own drawing: P i, then its ops)
  for l in scene:gmatch("[^\n]+") do
    local op = l:match("^(%S+)")
    if op == "P" then in_page = true; decor[#decor + 1] = l
    elseif op == "G" or op == "I" then in_page = false
    elseif in_page and op ~= "B" and op ~= "W" and op ~= "S" then decor[#decor + 1] = l end
  end
  emit(table.concat(decor, "\n"), 0, 0, 1, view_clip)
  for l in scene:gmatch("[^\n]+") do                 -- (the lines placed: I page x y id)
    local i, x, y, id = l:match("^I (%S+) (%S+) (%S+) (%S+)")
    if i and nv.lines[tonumber(id)] then
      emit(nv.lines[tonumber(id)], left + (tonumber(i) - 1) * (pagew + gap) + tonumber(x) * k, top + tonumber(y) * k, k, view_clip)
    end
  end
  emit(nv.overlay, 0, 0, 1, nil)
  -- (four lines, or four 1-pixel edges, of a colour closing a rectangle, one after another: a box's
  -- outline, as gfx.rect draws it unfilled)
  local res, i = {}, 1
  local function same(a, b) return a and b and a.op == "line" and b.op == "line" and table.concat(a.c, ",") == table.concat(b.c, ",") end
  local function edges(a, b, c, d)                       -- (paint.rs's outline: top, bottom, left, right)
    if not d then return false end
    for _, q in ipairs({ a, b, c, d }) do if q.op ~= "rect" or q.f ~= 1 or table.concat(q.c, ",") ~= table.concat(a.c, ",") then return false end end
    return a.h == 1 and b.h == 1 and c.w == 1 and d.w == 1 and a.x == b.x and a.w == b.w and a.x == c.x and a.y == c.y and c.y == d.y
           and c.h == d.h and math.abs(d.x + 1 - a.x - a.w) < 0.01 and math.abs(b.y + 1 - a.y - c.h) < 0.01
  end
  while i <= #out do
    local a, b, c, d = out[i], out[i + 1], out[i + 2], out[i + 3]
    if edges(a, b, c, d) then
      res[#res + 1] = { op = "rect", x = a.x, y = a.y, w = a.w, h = c.h, f = 0, c = a.c, dest = -1 }
      i = i + 4
      goto next
    end
    if same(a, b) and same(a, c) and same(a, d) then
      local xs, ys = {}, {}
      for _, q in ipairs({ a, b, c, d }) do xs[#xs + 1] = q.x1; xs[#xs + 1] = q.x2; ys[#ys + 1] = q.y1; ys[#ys + 1] = q.y2 end
      local x0, x1, y0, y1 = math.min(table.unpack(xs)), math.max(table.unpack(xs)), math.min(table.unpack(ys)), math.max(table.unpack(ys))
      local square = true
      for _, q in ipairs({ a, b, c, d }) do
        if not ((q.x1 == q.x2 and (q.x1 == x0 or q.x1 == x1)) or (q.y1 == q.y2 and (q.y1 == y0 or q.y1 == y1))) then square = false end
      end
      if square and x1 > x0 and y1 > y0 then
        res[#res + 1] = { op = "rect", x = x0, y = y0, w = x1 - x0, h = y1 - y0, f = 0, c = a.c, dest = -1 }
        i = i + 4
        goto next
      end
    end
    res[#res + 1] = out[i]
    i = i + 1
    ::next::
  end
  return res
end

-- the line (system) of the score's pages a point of the window is on, 1-based (0: none): its band on
-- the page, with a few staff spaces around it (the tests' reading order)
-- a layout's drawing list as the Lua engine's (lay.prims): from the core's layout, its slurs (their
-- curves, folds) as { k = "slur", pts, fold }, the rest not kept
function MOCK.prims(lay)
  if not (lay and lay.core) then return lay and lay.prims or {} end
  local out = {}
  for _, m in ipairs(require("score_query").marks(lay, { kinds = { slur = true } })) do
    if m.curve then out[#out + 1] = { k = "slur", pts = m.curve.pts, fold = m.curve.fold, base = m.curve.base } end
  end
  return out
end

function MOCK.system_of_first()
  for i = 1, 255 do
    local n, v = debug.getupvalue(MOCK.deferred or function() end, i)
    if not n then break end
    if n == "st" then return v.pages and v.pages.systems and v.pages.systems[1] end
  end
end
function MOCK.system_at(x, y)
  local st, PV
  for i = 1, 255 do
    local n, v = debug.getupvalue(MOCK.deferred or function() end, i)
    if not n then break end
    if n == "st" then st = v elseif n == "PV" then PV = v end
  end
  if not (st and PV and st.pages and st.pages.systems) then return 0 end
  for i, sy in ipairs(st.pages.systems) do
    local bx, by, bw, bh = require("score_where").system_rect(sy)
    local m = 4 * st.sp
    if x >= bx - m and x <= bx + bw + m and y >= by - m and y <= by + bh + m then return i end
  end
  return 0
end

function reaper.defer(fn)
  MOCK.deferred = fn
  if MOCK.record_frame == MOCK.frames and MOCK.nv and MOCK.nv.attached then
    for _, o in ipairs(MOCK.nv_ops()) do o.nv = true; MOCK.ops[#MOCK.ops + 1] = o end   -- (nv: read back from the view)
  end
  -- (MOCK.nv_strings, a test's: the native view's text, as gfx.drawstr's, in MOCK.strings and
  -- counted, each time what it shows changes)
  local nv = MOCK.nv_strings and MOCK.nv
  if nv and nv.attached and (nv.scene or nv.overlay) then
    local key = table.concat({ nv.scene or "", nv.overlay or "", table.concat(nv.rect or {}, ","), table.concat(nv.view or {}, ",") }, "\0")
    if key ~= nv.shown_key then
      nv.shown_key = key
      for _, o in ipairs(MOCK.nv_ops()) do
        if o.op == "text" then
          MOCK.strings[#MOCK.strings + 1] = o.s
          if o.face == "Leland" then MOCK.calls.music = (MOCK.calls.music or 0) + 1 end
          if o.face == "Leland Text" then MOCK.calls.dyn = (MOCK.calls.dyn or 0) + 1 end
        elseif o.op == "tri" then MOCK.calls.triangle = (MOCK.calls.triangle or 0) + 1
        end
      end
    end
  end
end
function reaper.atexit(fn) MOCK.atexit = fn end
MOCK.loop, MOCK.commands = { 0, 0 }, {}
function reaper.GetSet_LoopTimeRange(set, _, s, e) if set then MOCK.loop = { s, e } end return MOCK.loop[1], MOCK.loop[2] end
local function all_items()
  local out = {}
  for _, t in ipairs(MOCK.tracks or {}) do for _, it in ipairs(t.items or {}) do out[#out + 1] = it end end
  return out
end
function reaper.CountMediaItems() return #all_items() end
function reaper.GetMediaItem(_, i) return all_items()[i + 1] end
function reaper.Main_OnCommand(cmd)          -- (with the time selection it ran with)
  MOCK.last_command = cmd
  MOCK.commands[#MOCK.commands + 1] = { cmd = cmd, s = MOCK.loop[1], e = MOCK.loop[2] }
  if cmd == 40029 and (MOCK.undo_pos or 0) > 0 then undo_to(MOCK.undo_pos - 1) end           -- Undo
  if cmd == 40030 and MOCK.undo_states and MOCK.undo_states[(MOCK.undo_pos or 0) + 1] ~= nil then undo_to(MOCK.undo_pos + 1) end   -- Redo
  if cmd == 40200 then                       -- Insert empty space at time selection: later items move (no splitting here)
    for _, it in ipairs(all_items()) do
      if it.pos >= MOCK.loop[1] - 1e-9 then it.pos = it.pos + MOCK.loop[2] - MOCK.loop[1] end
    end
  end
end
function reaper.ShowConsoleMsg(s) MOCK.console = (MOCK.console or "") .. s end   -- (MOCK.console: what was written)

-- The editor's window as a test has it, in gfx's names: its inside w x h, the mouse and gfx.mouse_cap's bits, the
-- wheel turned (taken at the next frame). MOCK.ops: what the view shows at a recorded frame (MOCK.nv_ops)
gfx = { w = 1100, h = 560, mouse_x = 0, mouse_y = 0, mouse_cap = 0, mouse_wheel = 0, mouse_hwheel = 0 }
MOCK.ops = {}
function reaper.my_getViewport() return 0, 0, 1920, 1040 end
-- The mouse at x, y with these buttons (cap: gfx.mouse_cap), as a frame has it
function MOCK.mouse(cap, x, y)
  gfx.mouse_cap, gfx.mouse_x, gfx.mouse_y = cap, x, y
  MOCK.PV.handle_mouse()
end
-- The radial note menu open, as the core has it (radial_view.rs's "menu"), nil: none open. pages: each
-- page's groups, { id, label, angle (its direction), children (theirs too), default (one of them) }; group: the one chosen, hover: it or its
-- choice under the mouse
function MOCK.radial()
  local r = require("score.editor").radial({ op = "menu" })
  if not r.pages then return nil end
  local chosen = r.group
  r.group = nil
  for _, page in ipairs(r.pages) do
    for _, g in ipairs(page) do
      g.default = g.children and g.default and g.children[g.default] or nil
      if g.i == chosen then r.group = g end
    end
  end
  if r.hover then r.hover = r.hover == 0 and r.group or r.group.children[r.hover] end
  return r
end
-- ...opened on a notehead (h: query.lua's) by its act alone, the modifiers held (ctrl); a
-- frame without the right button lets it go
function MOCK.radial_open(h, ctrl)
  MOCK.PV.act("note_radial", { i = h.i, x = 400, y = 300, ui = 1, ctrl = ctrl or false, shift = false,
                               bounds = { left = 0, top = 0, right = 800, bottom = 600 } })
  return MOCK.radial()
end
-- ...the mouse taken over a group of it, then a choice of that group (by their labels), the right button and
-- the page's modifier held; what it shows then
function MOCK.radial_aim(group, choice)
  local r = MOCK.radial()
  local function over(list, label, radius, mods)
    for _, e in ipairs(list) do
      if e.label == label then
        local a = e.angle
        MOCK.mouse(2 | mods, r.x + radius * math.cos(a), r.y + radius * math.sin(a))
        return e
      end
    end
  end
  for p, page in ipairs(r.pages) do
    local mods = ({ 0, 4, 8 })[p]
    local g = over(page, group, (r.inner + r.middle) / 2, mods)
    if g then
      if choice then assert(over(g.children, choice, (r.middle + r.outer) / 2, mods), "radial: no choice " .. choice) end
      return MOCK.radial()
    end
  end
  error("radial: no group " .. group)
end
-- ...and the button let go there: what was chosen done
function MOCK.radial_pick(group, choice)
  MOCK.radial_aim(group, choice)
  MOCK.mouse(0, gfx.mouse_x, gfx.mouse_y)
end
-- MOCK.menu_choice: the item picked, by number (as REAPER counts them: submenu headers and
-- separators have none; 0 none), or by label: "Staccato" (the first item so named), or a path
-- through submenus, "Articulation>Staccato" (an item's shortcut, after a tab, left out). A label not
-- in the menu is an error, not a silent wrong pick.
function MOCK.menu_index(menu, want)
  local stack, n = {}, 0
  for part in (menu .. "|"):gmatch("([^|]*)|") do
    if part:sub(1, 1) == ">" then
      stack[#stack + 1] = part:sub(2)
    elseif part ~= "" then
      n = n + 1
      local flags, name = part:match("^([#!<]*)(.*)$")
      local leaf = name:gsub("\t.*", "")
      local path = #stack > 0 and table.concat(stack, ">") .. ">" .. leaf or leaf
      if path == want or (not want:find(">", 1, true) and leaf == want) then return n end
      if flags:find("<", 1, true) then stack[#stack] = nil end
    end
  end
end
-- a menu's answer (MOCK.menu_choice; MOCK.menu_choices: answers in turn, one a menu, before it),
-- MOCK.last_menu its text; MOCK.menu_log (when a test sets it to {}): each menu shown, { text =, x =, y = }
function MOCK.menu_answer(s, x, y)
  MOCK.last_menu = s
  if MOCK.menu_log then MOCK.menu_log[#MOCK.menu_log + 1] = { text = s, x = x, y = y } end
  local c = MOCK.menu_choice or 0
  if MOCK.menu_choices and #MOCK.menu_choices > 0 then c = table.remove(MOCK.menu_choices, 1) end
  if type(c) == "string" then
    c = MOCK.menu_index(s, c) or error("menu item not found: " .. c .. " (in " .. s .. ")")
  end
  return c
end

-- The native view (reaper_score_view.dll, on macOS reaper_ScoreEditor.dylib), faked: MOCK.nv holds what it was sent (where it goes, the scene, the lines by id, the
-- overlay, the view; nv.calls counts the calls). MOCK.nv_move(x, y, sp) moves the view as its own
-- input would (the wheel, a drag); MOCK.nv_dump(path) writes what it would draw now (for
-- hosts/reaper/score_view's examples/render).
-- a button of the ribbon pressed by its name (its tab shown for it), or a tab's menu (view, score, layout,
-- filter: a right-click on it): the running script's
function MOCK.ribbon(name) return require("score_where").ribbon(name) end

function MOCK.native_view()
  local nv = { lines = {}, view = { 0, 0, 8 }, changed = false, calls = {}, attached = false, sent = {} }
  MOCK.nv = nv
  local function count(n) nv.calls[n] = (nv.calls[n] or 0) + 1 end
  -- (a drag over the view held: MOCK.nv.panning)
  function reaper.ScoreView_Panning() return nv.panning == true end
  -- a popup menu shown, answered by MOCK.menu_answer
  function reaper.ScoreView_ShowMenu(x, y, text) count("ShowMenu"); return MOCK.menu_answer(text, x, y) end
  -- the system clipboard's text (MOCK.clipboard)
  function reaper.ScoreView_GetClipboard() return MOCK.clipboard or "" end
  function reaper.ScoreView_SetClipboard(t) MOCK.clipboard = t; return true end
  -- The editor's window: MOCK.own holds it once opened (open's fields: title, dock, x, y, its inside fw x fh;
  -- opened: how many times; docks: how many times docked or floated; closed_by: "user" or "editor");
  -- MOCK.init as it was opened. Its inside: gfx.w x gfx.h; scale: MOCK.own_scale or
  -- MOCK.retina or 1. Each "frame" counts one (MOCK.frames), closed past MOCK.max_frames (more of them: open
  -- again). MOCK.own_close() closes it as its close box does; MOCK.own_fail: open fails. Its mouse is gfx's (the
  -- wheel's turn taken once), or MOCK.own_mouse's { x =, y =, cap =, wheel =, hwheel = }; the focus and the
  -- mouse over it from MOCK.window_state (2, 1; both when none's set). Its keys: MOCK.chars, one a frame
  function reaper.ScoreView_Window(json)
    count("Window")
    local op = json:match('"op":"([%w_]+)"')
    local function num(k) return tonumber(json:match('"' .. k .. '":(%-?[%d.eE+]+)')) end
    local o = MOCK.own
    local past = false
    if op == "open" and not (o and o.open) and not MOCK.own_fail then
      MOCK.init = { w = num("w"), h = num("h"), d = num("dock"), x = num("x"), y = num("y") }
      o = { open = true, title = json:match('"title":"(.-)"'), dock = num("dock") or 1, x = num("x"), y = num("y"), fw = num("w"), fh = num("h"),
            opened = (o and o.opened or 0) + 1, docks = 0, frames = 0 }
      MOCK.own = o
    elseif op == "frame" and o and o.open then
      o.frames = o.frames + 1
      MOCK.frames = MOCK.frames + 1
      past = MOCK.frames > (MOCK.max_frames or 50) and #(MOCK.chars or {}) == 0
    elseif op == "dock" and o and o.open then
      o.dock, o.docks = o.dock ~ 1, o.docks + 1
    elseif op == "close" and o and o.open then
      o.open, o.closed_by = false, "editor"
    end
    if past or not (o and o.open) then return '{"open":false}' end
    local m = MOCK.own_mouse
    local mx, my, cap = gfx.mouse_x, gfx.mouse_y, gfx.mouse_cap
    local wheel, hwheel, key = 0, 0, 0
    if op == "frame" then key = table.remove(MOCK.chars or {}, 1) or 0 end
    if op == "open" or op == "frame" then
      if m then
        wheel, hwheel, m.wheel, m.hwheel = m.wheel or 0, m.hwheel or 0, 0, 0
      else
        wheel, hwheel, gfx.mouse_wheel, gfx.mouse_hwheel = gfx.mouse_wheel or 0, gfx.mouse_hwheel or 0, 0, 0
      end
    end
    if m then mx, my, cap = m.x or -1, m.y or -1, m.cap or 0 end
    local ws = MOCK.window_state or 7
    return string.format('{"open":true,"w":%d,"h":%d,"scale":%s,"dock":%d,"x":%d,"y":%d,"fw":%d,"fh":%d,"visible":true,"painted":0,'
                         .. '"mx":%s,"my":%s,"cap":%d,"wheel":%d,"hwheel":%d,"focus":%s,"over":%s,"key":%d}',
                         gfx.w, gfx.h, tostring(MOCK.own_scale or MOCK.retina or 1), o.dock, o.x, o.y, o.fw, o.fh, mx, my, cap, wheel, hwheel,
                         tostring(ws & 2 == 2), tostring(ws & 1 == 1), key)
  end
  function MOCK.own_close() if MOCK.own and MOCK.own.open then MOCK.own.open, MOCK.own.closed_by = false, "user" end end
  function reaper.ScoreView_Attach()
    count("Attach")
    nv.attached = MOCK.nv_window ~= false
    return nv.attached
  end
  function reaper.ScoreView_Detach() count("Detach"); nv.attached = false end
  function reaper.ScoreView_SetRect(x, y, w, h) count("SetRect"); nv.rect = { x, y, w, h } end
  function reaper.ScoreView_SetScene(t) count("SetScene"); nv.scene = t end
  function reaper.ScoreView_SetLine(id, t) count("SetLine"); nv.lines[id] = t; nv.sent[#nv.sent + 1] = id end
  function reaper.ScoreView_HasLine(id) return nv.lines[id] ~= nil end
  function reaper.ScoreView_SetOverlay(t) count("SetOverlay"); nv.overlay = t end
  function reaper.ScoreView_SetView(x, y, sp) count("SetView"); nv.view = { x, y, sp }; nv.changed = false end
  function reaper.ScoreView_GetView()
    -- (a middle or Alt + left drag pressed over the view pans it, by the drag's pixels, as the real
    -- view does between the script's frames: score_view's window.rs, score_mac's event monitor)
    local cap, mx, my, r = gfx.mouse_cap or 0, gfx.mouse_x or 0, gfx.mouse_y or 0, nv.rect
    local held = cap & 64 == 64 or (cap & 1 == 1 and cap & 16 == 16)
    if not held then if nv.pan then nv.pan, nv.panning = nil, false end   -- (a test's own nv.panning left as set)
    elseif nv.pan then
      local sx, sy = nv.pan.sx - (mx - nv.pan.x), nv.pan.sy - (my - nv.pan.y)
      if sx ~= nv.view[1] or sy ~= nv.view[2] then nv.view = { sx, sy, nv.view[3] }; nv.changed = true end
    elseif nv.attached and r and mx >= r[1] and mx < r[1] + r[3] and my >= r[2] and my < r[2] + r[4] then
      nv.pan, nv.panning = { x = mx, y = my, sx = nv.view[1], sy = nv.view[2] }, true
    end
    local c = nv.changed
    nv.changed = false
    return nv.view[1], nv.view[2], nv.view[3], c and 1 or 0
  end
end
function MOCK.nv_move(x, y, sp)
  MOCK.nv.view = { x, y, sp or MOCK.nv.view[3] }
  MOCK.nv.changed = true
end
function MOCK.nv_dump(path)
  local nv = MOCK.nv
  local out = { "@scene", nv.scene or "" }
  for id in (nv.scene or ""):gmatch("\nI %S+ %S+ %S+ (%d+)") do
    out[#out + 1] = "@line " .. id
    out[#out + 1] = nv.lines[tonumber(id)] or ""
  end
  out[#out + 1] = "@overlay"
  out[#out + 1] = nv.overlay or ""
  local r = nv.rect or { 0, 0, gfx.w, gfx.h }
  out[#out + 1] = string.format("@view %s %s %s %d %d", nv.view[1], nv.view[2], nv.view[3], r[3], r[4])
  -- (the view covers the window, the score in its place)
  out[#out + 1] = string.format("@window %d %d %d %d", r[1], r[2], gfx.w, gfx.h)
  local f = assert(io.open(path, "w"))
  f:write(table.concat(out, "\n"), "\n")
  f:close()
end

-- the core's calls (tools/luaenv.py)
if MOCK_CORE then
  for name, f in pairs(MOCK_CORE()) do reaper["ScoreCore_" .. name] = f end
end

-- REAPER's own functions, as the core's host calls them (tools/luaenv.py): what a test wraps in
-- Lua (score_undo.lua) doesn't see a write made from Rust, as in REAPER, where
-- the extension calls the C API
reaper.__native = { GetSetMediaItemTakeInfo_String = reaper.GetSetMediaItemTakeInfo_String,
                    GetSetMediaTrackInfo_String = reaper.GetSetMediaTrackInfo_String,
                    SetTempoTimeSigMarker = reaper.SetTempoTimeSigMarker, DeleteTempoTimeSigMarker = reaper.DeleteTempoTimeSigMarker,
                    GetSetTempoTimeSigMarkerFlag = reaper.GetSetTempoTimeSigMarkerFlag,
                    SetMediaItemInfo_Value = reaper.SetMediaItemInfo_Value,
                    InsertTrackAtIndex = reaper.InsertTrackAtIndex, SetMediaTrackInfo_Value = reaper.SetMediaTrackInfo_Value,
                    CreateTrackSend = reaper.CreateTrackSend, SetTrackSendInfo_Value = reaper.SetTrackSendInfo_Value,
                    SetMediaItemTakeInfo_Value = reaper.SetMediaItemTakeInfo_Value,
                    SetProjExtState = reaper.SetProjExtState,
                    Undo_BeginBlock2 = reaper.Undo_BeginBlock2, Undo_EndBlock2 = reaper.Undo_EndBlock2,
                    Undo_OnStateChangeEx = reaper.Undo_OnStateChangeEx }

-- what a test does to the editor's score without the editor: read again at the next frame, whatever the
-- project says; or only the window drawn again (frame.rs)
local function frame_op(op)
  assert(reaper.ScoreCore_EditorFrame(string.format('{"id":%d,"op":"%s"}', require("score.editor").id(), op)), "frame: " .. op)
end
function MOCK.reread() frame_op("edited") end
function MOCK.redraw() frame_op("draw") end
-- what the editor's frames read, counted from now on: MOCK.reads, "(score)" each time the score is read
-- again, and the names of the tracks whose notes that frame read from their MIDI
function MOCK.count_reads()
  MOCK.reads = {}
  if MOCK.counting then return end
  MOCK.counting = true
  local app, read = reaper.ScoreCore_App, nil
  assert(app(string.format('{"op":"log","on":true,"id":%d}', require("score.editor").id())))
  reaper.ScoreCore_App = function(json)
    if not json:find('"op":"frame"', 1, true) then return app(json) end
    read = {}
    local text = app(json)
    if text and text:find("MIDI read", 1, true) then
      MOCK.reads[#MOCK.reads + 1] = "(score)"
      for _, tr in ipairs(MOCK.tracks) do if read[tr] then MOCK.reads[#MOCK.reads + 1] = tr.name end end
    end
    read = nil
    return text
  end
  for _, name in ipairs({ "MIDI_GetNote", "MIDI_GetAllEvts" }) do
    local f = reaper[name]
    reaper[name] = function(take, ...)
      if read then read[reaper.GetMediaItemTake_Track(take)] = true end
      return f(take, ...)
    end
  end
end
-- the tracks the score shows
function MOCK.shown() return require("score_reads").tracks(0) end

-- (the native view there from the start, as in REAPER: the core's pages drawn
-- by it, read back by the tests through MOCK.nv_ops; a test calling MOCK.native_view() again
-- starts it afresh)
if MOCK_CORE then MOCK.native_view() end

return MOCK
