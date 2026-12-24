-- The editor's colours, for the tests (the core's own: core/score_core/src/paint.rs; was the script's
-- score/theme.lua): the Nocturne theme of the Cadence design for the chrome around the score
-- (a dark ground, light text, a lavender accent). The score itself stays black on white; on it the
-- accent marks the selection, the caret and note input. Each colour is { r, g, b } in 0..1.
local function hex(s)
  return { tonumber(s:sub(2, 3), 16) / 255, tonumber(s:sub(4, 5), 16) / 255, tonumber(s:sub(6, 7), 16) / 255 }
end

local TH = {
  bg = hex("#161826"),            -- side panels (note palette, instrument names), banners
  surface = hex("#232532"),       -- the toolbar
  text = hex("#e9e9ed"),
  DIVIDER = 0.16,                 -- dividers: `text` at this alpha
  accent = hex("#9184d9"),
  red = hex("#ec7a72"),           -- recording (rubato) on the dark chrome
  red_900 = hex("#3b2128"),
  yellow = hex("#e8c46a"),        -- the Link mode's Push / Pull (score and MIDI linked one way)
}
-- the ramps, 100 (lightest) to 900
local ACCENT = { "#f5f4ff", "#e7e5fe", "#d2cefd", "#b5abfc", "#968ae0", "#796cbf", "#5d5294", "#423a6a", "#2b2741" }
local NEUTRAL = { "#f3f5fe", "#e4e7f5", "#cfd3e5", "#b2b6ca", "#9397ab", "#75798c", "#595d6c", "#3f424d", "#292b31" }
for i = 1, 9 do
  TH["accent_" .. i .. "00"] = hex(ACCENT[i])
  TH["neutral_" .. i .. "00"] = hex(NEUTRAL[i])
end
TH.sel = TH.accent_600            -- (the score's selection)

return TH
