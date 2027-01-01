//! The keyboard: what a key does (`decide`), by the editor's state, and what of it changes only that
//! state (`apply`). A key is the window's code for it (as gfx.getchar gave them: editor_window.rs),
//! with the modifiers held (gfx.mouse_cap's: 4 Ctrl, 8 Shift, 16 Alt); the state, whether there's a
//! score, note input, rubato being recorded or its result shown, a message, lyrics being typed, notes
//! selected, bars selected, the marking selected and whether it has its notes, markings boxed, a break
//! selected. key_acts.rs does it. (Was Score Editor.lua's PV.handle_key.)

use serde_json::{json, Value};

use crate::editor::{Editor, Field::{Bool, Nil, Num}};
use crate::theory::TPQ;

pub const KEY_LEFT: i64 = 1818584692;
pub const KEY_RIGHT: i64 = 1919379572;
pub const KEY_UP: i64 = 30064;
pub const KEY_DOWN: i64 = 1685026670;
pub const KEY_HOME: i64 = 1752132965;
pub const KEY_DELETE: i64 = 6579564;

/// an act: its name, then its arguments
fn act(name: &str, args: Vec<Value>) -> Value {
    let mut v = vec![json!(name)];
    v.extend(args);
    Value::Array(v)
}

/// the digit (1-9) of a number key and whether Shift was held: the numpad's and the top row's digits,
/// QWERTY's shifted symbols (! @ # ...), AZERTY's unshifted ones (& é " ' ( - è _ ç; its 6, "-", stays zoom out)
pub fn digit_key(c: i64, cap: i64) -> Option<(i64, bool)> {
    let shift = cap & 8 == 8;
    if (49..=57).contains(&c) { return Some((c - 48, shift)) }
    let us = match c { 33 => 1, 64 => 2, 35 => 3, 36 => 4, 37 => 5, 94 => 6, 38 => 7, 42 => 8, 40 => 9, _ => 0 };
    if shift && us > 0 { return Some((us, true)) }
    let az = match c { 38 => 1, 233 => 2, 34 => 3, 39 => 4, 40 => 5, 232 => 7, 95 => 8, 231 => 9, _ => 0 };
    if !shift && az > 0 { return Some((az, false)) }
    None
}

/// the note value of a number key (DUR_KEYS: 1 a 64th ... 5 a quarter, 6 a half, 7 a whole)
fn dur_key(digit: i64) -> Option<i64> {
    match digit { 1 => Some(TPQ / 16), 2 => Some(TPQ / 8), 3 => Some(TPQ / 4), 4 => Some(TPQ / 2), 5 => Some(TPQ), 6 => Some(2 * TPQ), 7 => Some(4 * TPQ), _ => None }
}

/// what of the editor's state decides
#[derive(Default)]
pub struct State { pub editing: bool, pub input: bool, pub rubato: bool, pub rubato_result: bool, pub said: bool, pub lyric: bool, pub selection: bool,
                   pub bars: bool, pub mark: Option<String>, pub mark_ev: bool, pub marks: bool, pub brk: bool }

/// what a key does: the key as a character (a unicode character's code without its 'u'), its act (a name
/// and its arguments), whether the lyrics tool is offered it first, whether Esc's no-dot-no-tuplet
/// applies, whether it ends there (the scroll not kept within the pages after: rubato's keys, Ctrl+L)
#[derive(Debug, PartialEq)]
pub struct Key { pub c: i64, pub act: Value, pub lyric: bool, pub reset: bool, pub early: bool }

pub fn decide(c: i64, cap: i64, st: &State) -> Key {
    let c = if (0x75000000..0x76000000).contains(&c) { c - 0x75000000 } else { c };   // (a unicode character: 'u' << 24)
    let early = |act: Value, lyric: bool| Key { c, act, lyric, reset: false, early: true };
    // recording rubato: Enter done, Esc cancel, nothing else; its result shown: Enter or Esc keeps it
    if st.rubato {
        return early(match c { 13 => act("rubato_finish", vec![json!(true)]), 27 => act("rubato_finish", vec![json!(false)]), _ => act("none", vec![]) }, false);
    }
    if st.rubato_result && (c == 13 || c == 27) { return early(act("rubato_keep", vec![]), false) }
    // a message shown: Enter answers it yes (OK, a question's yes), Esc no
    if st.said && (c == 13 || c == 27) { return early(act("said", vec![json!(c == 13)]), false) }
    if c == 12 && st.editing && st.selection { return early(act("lyric_start", vec![]), st.lyric) }
    Key { c, act: chain(c, cap, st), lyric: st.lyric, reset: c == 27, early: false }   // (typing lyrics: theirs first, else they end)
}

/// the key's act, the first case that fits
fn chain(c: i64, cap: i64, st: &State) -> Value {
    let (ctrl, alt, shift) = (cap & 4 == 4, cap & 16 == 16, cap & 8 == 8);
    let ed = st.editing;
    let lower = if (65..=90).contains(&c) { c + 32 } else { c };
    let (digit, shifted) = match digit_key(c, cap) { Some((d, s)) => (Some(d), s), None => (None, false) };
    let none = || act("none", vec![]);
    let i = |n: i64| json!(n);
    let mark = st.mark.as_deref();
    let arrow_lr = c == KEY_LEFT || c == KEY_RIGHT;
    let arrow_ud = c == KEY_UP || c == KEY_DOWN;
    let delete = c == KEY_DELETE || c == 8;
    if c == 27 && st.input { return act("end_input", vec![]) }
    if c == 27 && ed { return act("deselect", vec![]) }
    if c == 26 { return act("undo", vec![]) }
    if c == 25 { return act("redo", vec![]) }
    if c == 19 && ctrl { return act("save", vec![]) }
    if c == 5 && ed { return act("dynamics_menu", vec![]) }
    if c == 6 && ed { return act("focus", vec![]) }
    if c == 2 && shift && ed { return act("insert_bar", vec![]) }
    if c == 1 && ctrl && (shift || alt) && ed {   // the bars selected's line (Shift), page (Alt), instruments (both)
        if !st.bars || st.input { return none() }
        return act(match (alt, shift) { (false, _) => "select_system", (true, false) => "select_page", _ => "select_instrument" }, vec![]);
    }
    if c == 1 && ctrl && ed { return act("select_all", vec![]) }
    if c == 7 && ctrl && ed { return act("go_to_bar", vec![]) }
    if c == 3 && ed { return act("copy", vec![]) }
    if c == 24 && ed { return act("cut", vec![]) }
    if c == 22 && ed { return act("paste", vec![]) }
    if lower == 114 && ed && !ctrl { return act("repeat", vec![]) }
    if lower == 121 && !ctrl && !alt && !st.input { return act("cursor_to_selection", vec![]) }
    if lower == 116 && ed && !ctrl && !alt { return act("bar_hotkey", vec![json!("time")]) }
    if lower == 107 && ed && !ctrl && !alt { return act("bar_hotkey", vec![json!("key")]) }
    if lower == 113 && ed && !ctrl && !alt { return act("bar_hotkey", vec![json!("clef")]) }
    if c == 47 && ed && !ctrl {                   // /: a grace note (in note input: the next note typed)
        if st.input { return act("grace_next", vec![]) }
        return if st.selection { act("add_grace", vec![]) } else { none() };
    }
    if lower == 120 && ed && !ctrl && !st.input && mark == Some("slur") { return act("flip_slur", vec![]) }
    if lower == 120 && ed && !ctrl && !st.input && mark == Some("tie") { return act("flip_tie", vec![]) }
    if lower == 120 && ed && !ctrl && mark == Some("artic") && st.mark_ev { return act("flip_articulations", vec![]) }
    if lower == 120 && ed && !ctrl && !st.input && st.selection { return act("flip_stems", vec![]) }
    if c == 32 { return act("play", vec![]) }
    let letter = (97..=103).contains(&lower);
    if !st.input && ed && !ctrl && letter && (st.selection || st.bars) {
        return act("start_letter", vec![json!((lower as u8 as char).to_string())]);
    }
    if st.input && ed && letter { return act("letter", vec![json!((lower as u8 as char).to_string())]) }
    if st.input && ed && (c == 48 || c == 224) { return act("rest", vec![]) }
    if ed && (c == 48 || c == 224) && st.selection { return act("delete_notes", vec![]) }
    if ctrl && alt && (digit == Some(1) || digit == Some(2)) && ed {   // a voice (note input: the next notes')
        let d = digit.unwrap_or(0);
        if st.input { return act("input_voice", vec![i(d)]) }
        return if st.selection { act("set_voice", vec![i(d)]) } else { none() };
    }
    if ctrl && shifted && !alt && digit.is_some() && ed && st.selection { return act("keep_chord_note", vec![i(digit.unwrap_or(0))]) }
    if ctrl && !alt && matches!(digit, Some(3 | 5 | 6 | 7)) && ed && st.selection { return act("tuplet", vec![i(digit.unwrap_or(0))]) }
    // (a rest selected takes a value, and dots, as notes selected do)
    let valued = st.selection || ed && mark == Some("rest");
    if let Some(d) = digit {
        if !ctrl && (alt || st.input || !st.selection) {   // a note value
            let Some(dur) = dur_key(d) else { return none() };
            let mode = if !st.input && valued { "value" } else if !st.input && ed { "start" } else { "" };
            return act("duration", vec![i(dur), json!(mode)]);
        }
        if !ctrl && ed { return act("interval", vec![i(d), i(if shifted { -1 } else { 1 })]) }
    }
    if c == 46 { return act(if !st.input && valued { "dot_notes" } else { "dot_cycle" }, vec![]) }
    if lower == 110 && ed { return act(if st.input { "end_input" } else { "start_input" }, vec![]) }
    if lower == 115 && ed { return act("slur", vec![]) }
    if c == 13 && ed && st.selection { return act("tie", vec![]) }
    if lower == 112 && ed && !st.input && st.selection { return act("pedal", vec![]) }
    if c == 104 && ed { return act("hairpin", vec![i(1)]) }
    if c == 72 && ed { return act("hairpin", vec![i(-1)]) }
    if c == 8 && ctrl && shift && ed && st.marks { return act("hide_marks", vec![]) }
    if c == 8 && ctrl && shift && ed && mark.is_some() { return act("hide_mark", vec![]) }
    if delete && ed && st.brk { return act("delete_break", vec![]) }
    if delete && ed && st.marks { return act("delete_marks", vec![]) }
    if delete && ed && mark.is_some() { return act("delete_mark", vec![]) }
    if delete && ed { return act("delete_notes", vec![]) }
    if arrow_ud && ed && st.selection && ctrl && shift { return act("cross", vec![i(if c == KEY_DOWN { 1 } else { -1 })]) }
    if arrow_ud && ed && st.selection {
        let dir = if c == KEY_UP { 1 } else { -1 };
        if ctrl { return act("transpose", vec![i(12 * dir)]) }
        if shift { return act("transpose", vec![i(dir)]) }
        return act("steps", vec![i(dir)]);
    }
    if arrow_ud && ed && !st.input && !ctrl && mark == Some("rest") { return act("move_rest", vec![i(if c == KEY_UP { 1 } else { -1 })]) }
    let dir = if c == KEY_RIGHT { 1 } else { -1 };
    if arrow_lr && ed && !st.input && mark == Some("clef") { return act("move_clef", vec![i(dir)]) }
    if arrow_lr && alt && ed && !st.input {
        // the selected bars (none: the edit cursor's) narrower / wider (Shift: finer); notes selected
        // and no bar: nothing
        if !(st.bars || !st.selection) { return none() }
        let step = if shift { 1.02 } else { 1.1 };
        return act("resize", vec![json!(if c == KEY_RIGHT { step } else { 1.0 / step })]);
    }
    if arrow_lr && ed && !st.input && st.bars { return act("move_passage", vec![i(dir), json!(shift)]) }
    if arrow_lr && ed && st.selection && !st.input { return act("move_selection", vec![i(dir)]) }
    if arrow_lr && st.input { return act("caret", vec![i(dir)]) }
    if c == 43 || c == 61 { return act("zoom", vec![i(1)]) }
    if c == 45 { return act("zoom", vec![i(-1)]) }
    if lower == 102 && !st.input { return act("follow", vec![]) }
    if c == KEY_LEFT { return act("scroll", vec![i(-10), i(0)]) }
    if c == KEY_RIGHT { return act("scroll", vec![i(10), i(0)]) }
    if c == KEY_UP { return act("scroll", vec![i(0), i(-4)]) }
    if c == KEY_DOWN { return act("scroll", vec![i(0), i(4)]) }
    if c == KEY_HOME { return act("scroll_home", vec![]) }
    none()
}

/// What of a key's act changes only the editor's state: note input ended, a grace note next, the voice
/// and the value of what's entered next, a dot more, the scroll; Esc's no dot or tuplet (reset)
pub fn apply(act: &Value, reset: bool, ed: &mut Editor) -> Result<(), String> {
    if reset { ed.change("dots", Num(0.0))?; ed.change("tuplet", Nil)?; }
    let num = |i: usize| act[i].as_f64();
    match act[0].as_str().unwrap_or("") {
        "end_input" => ed.change("input", Bool(false)),
        "grace_next" => ed.change("grace_next", Bool(!ed.grace_next)),
        "input_voice" => ed.change("voice", num(1).map_or(Nil, Num)),
        "dot_cycle" => ed.change("dots", Num((ed.dots + 1.0) % 3.0)),
        "duration" => {
            ed.change("dur", Num(num(1).ok_or("keys: a duration with no length")?))?;
            ed.change("dots", Num(0.0))
        }
        "scroll" => {
            let (dx, dy) = (num(1).unwrap_or(0.0), num(2).unwrap_or(0.0));
            ed.change("scroll_x", Num(ed.scroll_x + dx * ed.sp))?;
            ed.change("scroll_y", Num(ed.scroll_y + dy * ed.sp))
        }
        "scroll_home" => ed.change("scroll_x", Num(0.0)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits() {
        assert_eq!(digit_key(53, 0), Some((5, false)));
        assert_eq!(digit_key(53, 8), Some((5, true)));
        assert_eq!(digit_key(64, 8), Some((2, true)));       // QWERTY Shift+2
        assert_eq!(digit_key(233, 0), Some((2, false)));     // AZERTY é
        assert_eq!(digit_key(40, 8), Some((9, true)));       // ( with Shift: QWERTY's 9
        assert_eq!(digit_key(40, 0), Some((5, false)));      // without: AZERTY's 5
        assert_eq!(digit_key(64, 0), None);
        assert_eq!(digit_key(48, 0), None);
    }

    #[test]
    fn some_keys() {
        let on = || State { editing: true, ..State::default() };
        let k = |c: i64, cap: i64, st: State| decide(c, cap, &st).act;
        assert_eq!(k(3, 4, on()), json!(["copy"]));
        assert_eq!(k(0x75000000 + 99, 0, State { input: true, ..on() }), json!(["letter", "c"]));
        assert_eq!(k(53, 16, State { selection: true, ..on() }), json!(["duration", 960, "value"]));
        let rest = || State { mark: Some("rest".into()), ..on() };
        assert_eq!((k(53, 0, rest()), k(46, 0, rest())), (json!(["duration", 960, "value"]), json!(["dot_notes"])), "a rest selected: its value");
        assert_eq!(k(53, 0, State { mark: Some("dyn".into()), ..on() }), json!(["duration", 960, "start"]));
        assert_eq!(k(13, 0, State { rubato: true, ..State::default() }), json!(["rubato_finish", true]));
        assert_eq!(k(27, 0, State { selection: true, said: true, ..on() }), json!(["said", false]));
        assert_eq!(k(13, 0, State { said: true, ..on() }), json!(["said", true]));
        assert_eq!(k(27, 0, State { selection: true, ..on() }), json!(["deselect"]));
        assert_eq!(k(KEY_RIGHT, 16, State { selection: true, ..on() }), json!(["none"]));
        assert_eq!(k(47, 0, on()), json!(["none"]), "/: a grace note next only in note input");
        assert_eq!(k(47, 0, State { input: true, ..on() }), json!(["grace_next"]));
        let d = decide(27, 0, &State { lyric: true, ..on() });
        assert!(d.lyric && d.reset && !d.early, "Esc: the lyrics' first, no dot or tuplet after");
        assert!(decide(12, 4, &State { selection: true, ..on() }).early);
    }

    #[test]
    fn what_changes_only_the_editor() {
        let mut ed = Editor { sp: 10.0, input: true, ..Editor::default() };
        let v0 = ed.version;
        apply(&json!(["grace_next"]), false, &mut ed).unwrap();
        apply(&json!(["dot_cycle"]), false, &mut ed).unwrap();
        apply(&json!(["dot_cycle"]), false, &mut ed).unwrap();
        assert!(ed.grace_next && ed.dots == 2.0 && ed.version > v0, "the core's changes move the version");
        apply(&json!(["end_input"]), true, &mut ed).unwrap();       // Esc: input ended, no dots
        assert!(!ed.input && ed.dots == 0.0 && ed.tuplet.is_none());
        apply(&json!(["scroll", 0, 4]), false, &mut ed).unwrap();
        assert_eq!(ed.scroll_y, 40.0);
        apply(&json!(["scroll_home"]), false, &mut ed).unwrap();
        assert_eq!(ed.scroll_x, 0.0);
        apply(&json!(["duration", 960, "start"]), false, &mut ed).unwrap();
        assert!(ed.dur == 960.0 && ed.dots == 0.0, "a value chosen: it and no dot");
        apply(&json!(["copy"]), false, &mut ed).unwrap();
    }
}
