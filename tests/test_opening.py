"""The editor opening, as it always runs since the Lua layout engine was deleted (2026-12-13,
docs/HOSTS.md phase 7): page mode only (a long view saved before, page = 0, not taken), laid out
by the core, drawn by the native view (not found in the window for a few seconds: said there); the
export drawn and written by the core (export.rs). Without the extension, or
with an older one loaded until REAPER restarts (its core without a call the editor makes), REAPER's
box says so and the editor doesn't open."""
import os
import sys
import tempfile

from test_frontend import run
from luaenv import to_py

fails = 0


def check(label, ok, detail=""):
    global fails
    fails += not ok
    print(("PASS " if ok else "FAIL ") + label + (f"  ({detail})" if detail else ""))


SCORE = """
local Q = 960
local notes, t = {}, 0
for i = 1, 24 do notes[#notes + 1] = { t, t + Q, 60 + (i * 5) % 12, false }; t = t + Q end
MOCK.setup({ { name = "Flute", items = { { pos = 0, len = 12, notes = notes } } } }, { 1 })
MOCK.ext["ScoreEditor/page"] = "0"; MOCK.ext["ScoreEditor/no_smooth"] = "1"
MOCK.ext["ScoreEditor/port_banner_messages"] = "1"
"""
# (the script's st and PV, from its loop's upvalues; what the Score menu says of the export, a press
# of it)
LOOK = """for i = 1, 255 do
 local n, v = debug.getupvalue(MOCK.deferred, i)
 if not n then break end
 if n == "st" then MOCK.ST = v elseif n == "PV" then MOCK.PV = v end
end
local function menu(tab) MOCK.menu_choice = 0; MOCK.ribbon(tab); return MOCK.last_menu end
MOCK.got = { page = MOCK.ST.page, core = MOCK.ST.layout and MOCK.ST.layout.core == true, native = MOCK.nv.attached and MOCK.nv.scene ~= nil,
             page_item = menu("view"):find("Page mode", 1, true) ~= nil,
             export_hidden = menu("score"):find("|Export...", 1, true) == nil }   -- (greyed out, it has a # before it)
MOCK.ST.said = nil
MOCK.user_input = MOCK.export_to and (MOCK.export_to .. "|svg")
MOCK.ribbon("export")
MOCK.user_input = nil
MOCK.got.export_said = (MOCK.ST.said and MOCK.ST.said.text)
MOCK.got.export_notice = MOCK.ST.notice and MOCK.ST.notice.text
"""


def main():
    # ---- the extension there: page mode only, the core's layout, the view's drawing ----
    out = tempfile.mkdtemp()
    to = os.path.join(out, "score").replace("\\", "/")
    lua, mock, err = run(SCORE + f'MOCK.export_to = "{to}"\n', frames=12, events={8: LOOK})
    got = to_py(lua.eval("MOCK.got")) or {}
    nv = to_py(lua.eval("MOCK.nv")) or {}
    check("runs without Lua errors", err is None, err)
    check("page mode, the saved long view (page = 0) not taken", got.get("page") is True, got.get("page"))
    check("laid out by the core", got.get("core") is True, got.get("core"))
    check("drawn by the native view (attached, a scene of pages, lines sent)",
          got.get("native") is True and (nv.get("scene") or "").startswith("G ") and len(nv.get("sent") or []) > 0,
          (got.get("native"), len(nv.get("sent") or [])))
    check("no long view's switch in the View menu", got.get("page_item") is False, got.get("page_item"))
    svg = open(to + ".svg", encoding="utf-8").read() if os.path.exists(to + ".svg") else ""
    check("the export shown, pressed: the core's pages written as SVG (its noteheads)",
          got.get("export_hidden") is False and not got.get("export_said") and "Exported: " in (got.get("export_notice") or "")
          and svg.count("\ue0a4") >= 10,
          (got.get("export_hidden"), got.get("export_said"), got.get("export_notice"), len(svg), svg.count("\ue0a4")))

    # ---- the view that can't be put in the window: the score laid out all the same, said in REAPER's
    # console after a few seconds, once; put there later: drawn ----
    lua, mock, err = run(SCORE + "MOCK.nv_window = false\n", frames=300, events={290: LOOK})
    got, said = to_py(lua.eval("MOCK.got")) or {}, lua.eval("MOCK.console") or ""
    check("the view not attached: laid out all the same, nothing sent to it", err is None and got.get("core") is True and got.get("native") is False
          and not lua.eval("MOCK.nv.overlay"), (err, got.get("core"), got.get("native")))
    check("...said in the console after a few seconds, once", said.count("can't be shown") == 1, said)
    lua, mock, err = run(SCORE + "MOCK.nv_window = false\n", frames=70, events={50: "MOCK.nv_window = nil", 68: LOOK})
    got = to_py(lua.eval("MOCK.got")) or {}
    check("...attached a second later: the score and the toolbar in it, nothing said", err is None and got.get("native") is True and not lua.eval("MOCK.console")
          and (lua.eval("MOCK.nv.overlay") or "").count("\nT ") > 20, (err, got.get("native"), lua.eval("MOCK.console")))

    print("FAILS:", fails)
    return fails


if __name__ == "__main__":
    sys.exit(1 if main() else 0)
