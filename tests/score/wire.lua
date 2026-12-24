-- What the script tells the native core (its ScoreCore_* functions), as JSON.
local W = {}

local fmt, floor, mtype = string.format, math.floor, math.type
local function num(v)
  if mtype(v) == "integer" then return fmt("%d", v) end
  if v ~= v or v == math.huge or v == -math.huge then return "null" end
  if v == floor(v) and v > -2 ^ 53 and v < 2 ^ 53 then return fmt("%d", floor(v)) end
  return fmt("%.17g", v)
end

local ESC = { ['"'] = '\\"', ["\\"] = "\\\\", ["\n"] = "\\n", ["\r"] = "\\r", ["\t"] = "\\t" }
-- (the control characters by their bytes, not %c: in a UTF-8 locale macOS's iscntrl takes 0x80 to
-- 0x9F too, which would cut a UTF-8 character's bytes apart; REAPER runs Lua in the C locale)
local CTRL = '[%z\1-\31\127"\\]'
local function str(s)
  if not s:find(CTRL) then return '"' .. s .. '"' end
  return '"' .. s:gsub(CTRL, function(c) return ESC[c] or fmt("\\u%04x", c:byte()) end) .. '"'
end

-- any value: a table with keys 1 to n as a list (an empty one: []), else an object (its keys as
-- strings); what JSON has no word for (a function, REAPER's object): null
local function value(v, out)
  local t = type(v)
  if t == "number" then out[#out + 1] = num(v)
  elseif t == "string" then out[#out + 1] = str(v)
  elseif t == "boolean" then out[#out + 1] = v and "true" or "false"
  elseif t == "table" then
    local n, keys = #v, 0
    for _ in pairs(v) do keys = keys + 1 end
    if keys == n then
      out[#out + 1] = "["
      for i = 1, n do
        if i > 1 then out[#out + 1] = "," end
        value(v[i], out)
      end
      out[#out + 1] = "]"
    else                                          -- (its keys in order: the same table, the same text)
      local named = {}
      for k, x in pairs(v) do
        if type(x) ~= "function" then
          named[#named + 1] = { type(k) == "number" and num(k) or k, x }
        end
      end
      table.sort(named, function(a, b) return a[1] < b[1] end)
      out[#out + 1] = "{"
      for i, e in ipairs(named) do
        out[#out + 1] = (i > 1 and "," or "") .. str(e[1]) .. ":"
        value(e[2], out)
      end
      out[#out + 1] = "}"
    end
  else
    out[#out + 1] = "null"
  end
end
function W.json(v)
  local out = {}
  value(v, out)
  return table.concat(out)
end

return W
