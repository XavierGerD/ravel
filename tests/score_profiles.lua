-- MIDI profiles (MIDI_PROFILES.md) as the tests make and change them, through the core's calls (the
-- script has no use for these since MIDI Setup is the core's: docs/HOSTS.md phase 7; was
-- score/profiles.lua): how an instrument's markings are written to MIDI, one rule per marking. JSON
-- files, one per profile: the editor's own, read-only, and the user's (score_reads.lua has their folders).
local P = {}
local PT = require("score.port")
local W = require("score.wire")
local LN = require("score_reads").LN

P.FORMAT, P.VERSION = "ScoreEditor MIDI profile", 1
P.NONE = "None"                                    -- (no profile: a name no profile can have)
P.FACTORY_DIR = LN.FACTORY_DIR

-- A rule: { type = "none" } or
--   keyswitch { note, velocity, channel }   cc { cc, value }   program { program }   channel { channel }
--   repeat { rate } (tremolo: notes written by the editor)
--   shorten { length } (staccato, staccatissimo: the notes played that percent of their written
--   length; Sample's also keep their lane, cc and value, as its encoding)
-- and on a dynamics row: velocity, cc_velocity (both); fp's cc also `after`, a hairpin's `ramp`.
-- What a profile's rules are, in Rust (core/score_core/src/midi_rules.rs; docs/HOSTS.md phase
-- 6 step 21, the Lua's own gone since 2026-12-11): the markings by group with their labels and
-- types, a rule as shown, what a rule of a type asks for and what was typed read as one, the
-- notes by name, MIDI Setup's rows and warnings. P.rules(of, args): its answer for `of` (args as
-- midi_rules::run_lua takes them), e.g.
--   P.rules("blank").staccato             { type = "none" }
--   P.rules("rule_text", { rule = r })    { "Keyswitch", "C1" }
--   P.rules("rule_from", { id, t, texts, dyn_cc })   { rule = ... } or { error = why }
function P.rules(of, args)
  args = args or {}
  args.op, args.of = "midi_rules", of
  return PT.chunk(reaper.ScoreCore_Dialogs(W.json(args)), "ScoreCore_Dialogs")
end

-------------------------------------------------------------------------------- the files --
-- The profiles' JSON and files in Rust (core/score_core/src/profiles.rs and profile_files.rs:
-- ScoreCore_ProfileFromJson, ScoreCore_ProfileToJson, ScoreCore_ProfileFiles; docs/HOSTS.md
-- phases 1 and 2): the files, names, order and messages the Lua's had (its own gone since
-- 2026-12-11, phase 6). A NUL byte can't cross into the core: text holding one isn't a profile,
-- and a name holding one is refused.

P.dir = LN.profile_dir

-- a profile as written to its file (only rules it knows; none, as none)
function P.to_json(profile)
  local text = reaper.ScoreCore_ProfileToJson(W.json({ name = profile.name, rules = profile.rules }))
  if not text then error("ScoreCore_ProfileToJson: " .. tostring(reaper.ScoreCore_Error and reaper.ScoreCore_Error()), 0) end
  return text
end

-- the core's answer for the files: op, and the folders it looks in
local function files(op, args)
  args.op, args.factory, args.user = op, P.FACTORY_DIR, P.dir()
  local json = W.json(args)
  if json:find("\\u0000", 1, true) then return { error = "A profile's name can't hold a NUL character." } end
  return PT.chunk(reaper.ScoreCore_ProfileFiles(json), "ScoreCore_ProfileFiles")
end
-- the core reads the profiles again (their files, or the resource folder, changed by a test)
function P.changed()
  if reaper.ScoreCore_LanesProfiles then reaper.ScoreCore_LanesProfiles(P.FACTORY_DIR .. "\n" .. P.dir()) end
end
local changed = P.changed
local function plain(profile) return { name = profile.name, rules = profile.rules } end

-- every profile: the editor's own first (p.factory: read-only), then the user's (one named as one
-- of the editor's left out); each with its file (p.file)
function P.list()
  local r = files("list", {})
  return r.error and {} or r
end

-- a profile in a list, by name (case aside)
function P.find(list, name)
  local key = (name or ""):lower()
  for _, p in ipairs(list) do if p.name:lower() == key then return p end end
end

-- a profile written to its file (the one it was read from, else one named after it: profile.file):
-- true, else false and why
function P.save(profile)
  local r = files("save", { profile = plain(profile), file = profile.file })
  if r.error then return false, r.error end
  profile.file = r.file
  changed()
  return true
end

-- a marking's rule set in a profile (not one of the editor's) and the profile saved: true, else false and why
function P.set_rule(profile, id, rule)
  if profile.factory then return false, "The editor's own profiles can't be changed." end
  if not profile.rules[id] then return false, "Not a marking: " .. tostring(id) end
  local old = profile.rules[id]
  profile.rules[id] = rule
  local ok, err = P.save(profile)
  if not ok then profile.rules[id] = old; return false, "The profile could not be saved: " .. tostring(err) end
  return true
end

local function made(r)
  if r.error then return nil, r.error end
  changed()
  return r.profile
end
-- a new profile from scratch, saved: it, else nil and why (a name typed: trimmed, refused when
-- empty or taken)
function P.create(name) return made(files("create", { name = name or "" })) end

-- a copy of a profile (one of the editor's too) under a new name, the user's, saved: it, else nil and why
function P.duplicate(profile, name) return made(files("duplicate", { name = name or "", rules = profile.rules })) end

-- a profile renamed, its file with it: true, else false and why (the editor's own can't be)
function P.rename(profile, name)
  local r = files("rename", { profile = plain(profile), file = profile.file, is_factory = profile.factory and true or false, to = name or "" })
  if r.error then return false, r.error end
  profile.name, profile.file = r.name, r.file
  changed()
  return true
end

-- a profile's file deleted: true, else false and why (the editor's own can't be)
function P.delete(profile)
  local r = files("delete", { name = profile.name, file = profile.file, is_factory = profile.factory and true or false })
  if r.error then return false, r.error end
  return true
end

return P
