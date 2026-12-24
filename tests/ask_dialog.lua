-- For the tests: a dialog and a question of their own, answered by a function of theirs, as the script
-- could ask before the core kept what each is for (core/score_core/src/asks.rs). Given the script's PV:
--   PV.input(title, fields, on_ok)   fields: { { label, value, more width } }; on_ok(values) on OK: nil, or
--                                    what's wrong, said in the dialog opened again
--   PV.ask(text, yes, on_yes)        the banner's question; on_yes() on its yes
return function(PV)
  local ED = require("score.editor")
  -- (each for an act of the script's own, PV.RUN's: done from OK or the yes, by a key or the mouse, as any is)
  function PV.input(title, fields, on_ok)
    local fs = {}
    for k, f in ipairs(fields) do fs[k] = { label = f[1], value = PV.hex(f[2] or ""), extra = f.extra or f[3] } end
    PV.RUN.typed_in_a_test = function(values)
      local problem = on_ok(values)
      if problem then ED.dialog({ op = "reopen", error = problem }) end
    end
    ED.dialog({ op = "open", title = title, fields = fs, left = PV.held(), act = "own", facts = { run = "typed_in_a_test" } })
  end
  function PV.ask(text, yes, on_yes)
    PV.RUN.asked_by_a_test = on_yes
    ED.say({ op = "say", text = text, yes = yes, act = "own", facts = { run = "asked_by_a_test" } })
  end
end
