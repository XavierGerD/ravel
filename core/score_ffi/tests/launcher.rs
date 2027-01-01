//! The little Lua left of the Score Editor: its action (Score Editor.lua), which only calls the extension, and the
//! block in REAPER's __startup.lua, which only registers that action. What the extension does as REAPER starts
//! (ScoreCore_Startup, app.rs): the toolbar button put back, the editor opened, unless the View tab has them off.
use crate::common;
use common::*;
use std::path::Path;

fn script(rel: &str) -> String { std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../hosts/reaper/scripts").join(rel)).unwrap() }
fn code(text: &str) -> Vec<&str> { text.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with("--")).collect() }
fn running() -> bool { let op = c(r#"{"op":"running"}"#); ask(unsafe { score_ffi::app::ScoreCore_App(op.as_ptr()) }, "running")["id"].as_i64().unwrap_or(0) != 0 }

#[test]
fn the_action_and_the_startup_block() {
    let (action, block) = (script("ScoreEditor/Score Editor.lua"), script("startup_block.lua"));
    let a = code(&action).join("\n");
    assert!(a.contains("reaper.get_action_context()") && a.contains("reaper.ScoreCore_Run(cmd, section)") && a.contains("The Score Editor needs its extension"),
            "the action: the extension's editor, with its own command and section; without it, said to install again");
    let b = code(&block).join("\n");
    assert!(b.contains("AddRemoveReaScript(true, 0, path, true)") && b.contains("reaper.ScoreCore_Startup(") && b.contains("reaper.ScoreCore_Startup and reaper.file_exists(path)"),
            "REAPER starting: the action registered, the rest the extension's; no extension or no script: nothing");
    assert!(code(&action).len() + code(&block).len() < 20, "no more Lua than that: {}", code(&action).len() + code(&block).len());
}

#[test]
fn as_reaper_starts() {
    let _one = alone();
    let s = Session::with(project(vec![]), |w, _| w.toolbar = Some(String::new()));
    // (the button off: taken off, as a button Windows' setup wrote into reaper-menu.ini is there again as REAPER starts)
    for (off, open, button) in [(None, true, "41+ "), (Some("autostart"), false, "41+ "), (Some("toolbar_button"), true, "41- ")] {
        for k in ["autostart", "toolbar_button"] { s.h.setting_set("ScoreEditor", k, if Some(k) == off { "0" } else { "1" }); }
        s.win(|w| w.toolbar = Some(String::new()));
        score_ffi::app::ScoreCore_Startup(41);
        let was = running();
        assert_eq!((was, s.win(|w| w.toolbar.clone().unwrap())), (open, button.to_string()), "{off:?} off");
        if was {
            score_ffi::app::ScoreCore_Run(41, 0);
            assert!(!running(), "its action run again: closed");
        }
    }
}
