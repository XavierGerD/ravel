"""The little Lua that's left of the Score Editor: its action (Score Editor.lua), which only calls the
extension, and the block in REAPER's __startup.lua, which only registers that action. And what the
extension does as REAPER starts (ScoreCore_Startup, app.rs): the toolbar button put back, the editor
opened, unless the View tab has them switched off."""
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from luaenv import ROOT, lua54, runtime

fails = 0
ACTION, BLOCK = ROOT / "hosts/reaper/scripts/ScoreEditor/Score Editor.lua", ROOT / "hosts/reaper/scripts/startup_block.lua"
STUB = """CALLS = {}
local function call(name) return function(...) CALLS[#CALLS + 1] = name .. " " .. table.concat({ ... }, " ") end end
reaper = { get_action_context = function() return true, "Score Editor.lua", 0, 41 end, ScoreCore_Run = call("run"), ScoreCore_Startup = call("startup"),
           ShowMessageBox = call("box"), defer = function() end, GetResourcePath = function() return "/res" end,
           file_exists = function() return true end, AddRemoveReaScript = function(add, sec, path) CALLS[#CALLS + 1] = "add " .. path return 41 end }
"""


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail != "" else ""))


def calls(script, more=""):
    lua = lua54.LuaRuntime()
    lua.execute(STUB + more)
    lua.execute(script.read_text(encoding="utf-8"))
    return list(lua.eval("CALLS").values())


def started(ext=""):
    """REAPER started: whether the editor is open then, and what was asked of the toolbar"""
    lua = runtime()
    lua.execute(f"MOCK = dofile([[{ROOT / 'tests/mock_reaper.lua'}]]); MOCK.setup({{}}, {{}}); TB = ''")
    lua.execute("function reaper.ScoreEditor_ToolbarButton(cmd, add) TB = TB .. cmd .. (add and '+' or '-') return 1 end\n" + ext)
    lua.execute("reaper.ScoreCore_Startup(41)")
    running = lambda: int(re.search(r"id ?= ?(\d+)", lua.eval('reaper.ScoreCore_App([[{"op":"running"}]])')).group(1)) != 0
    was = running()
    if was:
        lua.execute("reaper.ScoreCore_Run(41, 0)")       # (its action again: closed)
        check("...its action run again: closed", not running())
    return was, lua.eval("TB")


check("the action: the extension's editor, with its own command and section", calls(ACTION) == ["run 41 0"], calls(ACTION))
got = calls(ACTION, "reaper.ScoreCore_Run = nil")
check("...the extension missing or older: said, to install again", len(got) == 1 and got[0].startswith("box The Score Editor needs its extension"), got)
check("REAPER starting: the action registered, the rest the extension's", calls(BLOCK) == ["add /res/Scripts/ScoreEditor/Score Editor.lua", "startup 41"], calls(BLOCK))
check("...no extension, or the script gone: nothing", calls(BLOCK, "reaper.ScoreCore_Startup = nil") == [] and calls(BLOCK, "reaper.file_exists = function() return false end") == [])
r = started()
check("as REAPER starts: the button on the toolbar, the editor open", r == (True, "41+"), r)
r = started('MOCK.ext["ScoreEditor/autostart"] = "0"')
check("...Open at startup off: the button only", r == (False, "41+"), r)
r = started('MOCK.ext["ScoreEditor/toolbar_button"] = "0"')
check("...the button off: the editor only", r == (True, ""), r)
code = [x for x in (ACTION.read_text(encoding="utf-8") + BLOCK.read_text(encoding="utf-8")).splitlines() if x.strip() and not x.lstrip().startswith("--")]
check("no more Lua than that: under 20 lines", len(code) < 20, len(code))
print("FAILS:", fails)
sys.exit(1 if fails else 0)
