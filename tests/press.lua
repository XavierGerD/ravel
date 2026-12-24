-- For the tests: the mouse's press a step at a time, as the core has it (press_view.rs, lifts.rs, drops.rs:
-- ScoreCore_EditorPress's ops press, set, lift, drag, crossed, live, release, end), which the script's one
-- call of the mouse (ED.mouse) does whole. ED.press(op): its answer, a change taken
return function(ED)
  function ED.press(op)
    op.id = ED.id()
    local text = reaper.ScoreCore_EditorPress(require("score.wire").json(op))
    if not text then error("press: " .. tostring(op.op) .. ": " .. tostring(reaper.ScoreCore_Error and reaper.ScoreCore_Error()), 2) end
    ED.frame()
    return assert(load(text))()
  end
end
