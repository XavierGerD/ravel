-- >>> ScoreEditor (managed by install.ps1 / install.sh; delete this block to remove)
do
  -- the action registered (or found again); the extension does the rest: its toolbar button, opening at startup
  local path = reaper.GetResourcePath() .. "/Scripts/ScoreEditor/Score Editor.lua"
  if reaper.ScoreCore_Startup and reaper.file_exists(path) then
    reaper.ScoreCore_Startup(reaper.AddRemoveReaScript(true, 0, path, true))
  end
end
-- <<< ScoreEditor
