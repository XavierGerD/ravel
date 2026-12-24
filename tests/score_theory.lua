-- Pitch spelling and key signatures as the Lua editor had them (its score/theory.lua, gone from the script
-- since the core spells: core/score_core/src/theory.rs), kept to compare the core's with
-- (tools/check_core.py).
local T = {}

T.STEP_PC = { [0] = 0, 2, 4, 5, 7, 9, 11 }   -- C D E F G A B
local STEP_FIFTHS = { [0] = 0, 2, 4, -1, 1, 3, 5 }  -- line-of-fifths position of each natural step
local SHARP_ORDER = { 3, 0, 4, 1, 5, 2, 6 }         -- F C G D A E B
local FLAT_ORDER = { 6, 2, 5, 1, 4, 0, 3 }          -- B E A D G C F

-- step -> alteration (-1, 0, 1) for a key signature of `fifths` sharps (>0) or flats (<0)
local alters_cache = {}
function T.key_alters(fifths)                       -- (cached: callers only read it)
  if alters_cache[fifths] then return alters_cache[fifths] end
  local alters = { [0] = 0, 0, 0, 0, 0, 0, 0 }
  alters_cache[fifths] = alters
  for i = 1, math.min(math.abs(fifths), 7) do
    if fifths > 0 then alters[SHARP_ORDER[i]] = 1 else alters[FLAT_ORDER[i]] = -1 end
  end
  return alters
end

-- Spell a MIDI pitch in a key: returns step (0-6), alter (-2..2), octave (MIDI octave, C4 = 60).
-- Chromatic notes take the spelling closest to the key's centre on the line of fifths
-- (ties go to the sharp spelling, e.g. the leading note of a minor key).

-- Spelling of `pitch` in the key of `fifths`: diatonic notes first, then the spelling nearest the
-- key on the line of fifths. In a minor key the raised 6th and 7th follow the scale (G# in A minor,
-- F double-sharp in G# minor).
local spell_memo = {}
function T.spell(pitch, fifths, minor)
  local mkey = pitch * 64 + (fifths + 8) * 2 + (minor and 1 or 0)
  local m = spell_memo[mkey]
  if m then return m[1], m[2], m[3] end
  local step, alter, octave = T.spell_uncached(pitch, fifths, minor)
  spell_memo[mkey] = { step, alter, octave }
  return step, alter, octave
end

function T.spell_uncached(pitch, fifths, minor)
  local pc = pitch % 12
  local alters = T.key_alters(fifths)
  local center = fifths + 2
  local raised6, raised7 = fifths + 6, fifths + 8     -- line-of-fifths positions in the relative minor
  local best_step, best_alter, best_cost
  for step = 0, 6 do
    local a = (pc - T.STEP_PC[step] + 6) % 12 - 6
    if math.abs(a) <= 2 then
      local cost
      local q = STEP_FIFTHS[step] + 7 * a
      if a == alters[step] then
        cost = -1                                   -- diatonic: always preferred
      elseif minor and (q == raised7 or q == raised6) then
        cost = -0.5
      else
        cost = math.abs(q - center) + (a < 0 and 0.5 or 0) + (math.abs(a) == 2 and 10 or 0)
      end
      if not best_cost or cost < best_cost then best_step, best_alter, best_cost = step, a, cost end
    end
  end
  local octave = (pitch - best_alter - T.STEP_PC[best_step]) // 12 - 1
  return best_step, best_alter, octave
end

return T
