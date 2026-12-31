//! A key typed in an editor's window, done whole (was Score Editor.lua's
//! PV.handle_key and PV.key_run). keys.rs decides what it does, with the keys the user gave (bindings.rs); here it's done: the lyrics being typed
//! offered it first, what changes only the editor's state made there, the act it's for run (actions.rs)
//! with its facts. Not for the keys of what's open over the score (the dialog, the radial menu,
//! Instrument Setup: app.rs, in score_ffi).

use serde_json::{json, Value};

use crate::asks;
use crate::desk::{Desk, Edits};
use crate::frame;
use crate::keys::{self, State};
use crate::mouse_acts::left_to_do;
use crate::scroll;

/// what of the editor decides what a key does
fn state(desk: &mut dyn Desk) -> State {
    let editing = desk.act().shown;
    let selection = editing && Edits::new(desk).any_selected();
    let a = desk.act();
    let ed = &*a.ed;
    let mark = ed.mark.as_ref().filter(|_| editing);
    State {
        editing, selection, input: ed.input, said: ed.said.is_some(), rubato: ed.recording.is_some(), rubato_result: ed.rubato_result.is_some(),
        lyric: ed.lyric.is_some(), marks: !ed.others.marks.is_empty(), brk: ed.others.brk.is_some(),
        bars: editing && a.passage().is_some(), mark: mark.map(|m| m.kind.clone()),
        mark_ev: mark.and_then(|m| a.lay.marks.get(m.i.checked_sub(1)?)).is_some_and(|m| m.ev.is_some()),
    }
}

/// a key (op: c its code, cap the modifiers held, mx, my the mouse, view the window) done. The answer, what's
/// left to the window's side: acts, the answers of the acts done that have something for it (as
/// mouse_acts.rs's); clamp: the scroll to be kept within the pages once they're done with
pub fn press(desk: &mut dyn Desk, op: &Value) -> Result<Value, String> {
    let num = |k: &str| op[k].as_f64().unwrap_or(0.0);
    let cap = num("cap") as i64;
    let st = state(desk);
    let k = desk.act().ed.keys.decide(num("c") as i64, cap, &st);      // (the user's keys: bindings.rs)
    let mut acts = Vec::new();
    let run = |desk: &mut dyn Desk, acts: &mut Vec<Value>, name: &str, mut facts: Value| -> Result<Value, String> {
        facts["act"] = json!(name);
        facts["held"] = json!(cap & 1 == 1);
        let mut r = asks::act(desk, &facts)?;
        if r.get("did").is_none() { r["did"] = json!(name) }
        if left_to_do(&r) { acts.push(r.clone()) }
        Ok(r)
    };
    if k.lyric {                                    // typing lyrics: their keys, else done
        let r = run(desk, &mut acts, "lyric_key", json!({ "c": op["c"], "ctrl": cap & 4 != 0 }))?;
        if r["mine"] == true { return Ok(json!({ "acts": acts })) }
        if r["edited"] == true && r["laid"] == true { frame::run(desk, &json!({ "op": "look", "view": op["view"] }))?; }
    }
    keys::apply(&k.act, k.reset, desk.act().ed)?;
    let (name, a, b) = (k.act[0].as_str().unwrap_or("none"), &k.act[1], &k.act[2]);
    let (does, facts) = match name {
        // (nothing, or only the editor's state: made above)
        "none" | "end_input" | "grace_next" | "dot_cycle" | "scroll" | "scroll_home" => ("", json!({})),
        // (REAPER's own commands: the window's side runs them)
        "undo" | "redo" | "save" | "play" => { let r = json!({ "run": name }); acts.push(r); return Ok(json!({ "acts": acts, "clamp": true })) }
        "rubato_keep" => { desk.act().ed.keep_rubato(); ("", json!({})) }
        "said" => {
            let mut r = asks::said(desk, *a == true, cap & 1 == 1)?;
            if let Some(d) = r.get_mut("done") { let d = d.take(); if left_to_do(&d) { acts.push(d) } }
            ("", json!({}))
        }
        "input_voice" => {
            let e = desk.act();
            e.ed.toast(&format!("Note input in voice {a}."));
            ("", json!({}))
        }
        "zoom" => {
            let q = json!({ "op": "zoom", "dir": a, "mouse": { "x": op["mx"], "y": op["my"] }, "view": op["view"] });
            let e = desk.act();
            scroll::run(&q, e.ed, e.h, e.lay, e.pages)?;
            ("", json!({}))
        }
        "rubato_finish" => ("rubato_finish", json!({ "apply": a })),
        "select_all" => ("select_staves", json!({})),
        "bar_hotkey" => ("bar_hotkey", json!({ "kind": a })),
        "add_grace" => ("grace", json!({})),
        "flip_articulations" => ("flip_articulations", json!({ "mark": true })),
        "start_letter" | "letter" => ("letter", json!({ "letter": a, "start": name == "start_letter" })),
        "set_voice" => ("voice", json!({ "v": a })),
        "keep_chord_note" => ("keep_chord_note", json!({ "k": a })),
        "tuplet" => ("tuplet", json!({ "n": a })),          // (in note input: the note just entered)
        // (its value, no dot: made above; nothing selected: note input with it)
        "duration" => (match b.as_str() { Some("value") => "value", Some("start") => "input", _ => "" }, json!({})),
        "interval" => ("interval", json!({ "n": a, "dir": b, "hear": true })),   // (the chord heard)
        "dot_notes" => ("value", json!({ "dots": "dot" })),
        "start_input" => ("input", json!({})),
        "hairpin" | "cross" | "move_clef" | "move_rest" | "move_selection" | "caret" => (name, json!({ "dir": a })),
        "transpose" | "steps" => (name, json!({ "by": a, "hear": true })),   // (heard, as when clicked: F50)
        "resize" => ("bar_width", json!({ "by": a })),
        "move_passage" => ("move_passage", json!({ "dir": a, "extend": b })),
        "follow" => ("switch", json!({ "name": "follow" })),
        // (the rest: the act of its name)
        _ => (name, json!({})),
    };
    if !does.is_empty() { run(desk, &mut acts, does, facts)?; }
    Ok(json!({ "acts": acts, "clamp": !k.early }))
}
