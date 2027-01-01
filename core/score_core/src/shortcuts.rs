//! The keyboard's shortcuts, as a table: what keys.rs's `decide` does with a key, said once, for the menus' labels
//! (ribbon.rs), the manual's shortcuts page and its keys wherever an entry names one (manual/src: a
//! `<kbd data-key="copy">Ctrl+C</kbd>` is this table's `copy`), and the file the editor writes next to the manual it
//! opens (`script`), which the manual's own script (manual/js/keys.js) puts in those places.
//!
//! The keys are named as Windows and Linux name them, Ctrl for gfx.mouse_cap's 4 and Alt for its 16; the manual's
//! script names them as macOS does (Command, Option) when it's read there. Its tests hold keys.rs to the table: each
//! row's presses do its act, and every act a key can do has a row. They also write the manual's files from it
//! (RAVEL_WRITE_MANUAL=1 cargo test -p score_core shortcuts), and fail while what's there isn't what they'd write.

use serde_json::{json, Map, Value};

use crate::keys::{State, KEY_DELETE, KEY_DOWN, KEY_HOME, KEY_LEFT, KEY_RIGHT, KEY_UP};

/// when a shortcut does what its row says: the editor's state it needs
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum When {
    /// whatever is selected (a score shown)
    Editing,
    /// in note input
    Input,
    /// not in note input, nothing selected
    Nothing,
    /// notes selected, not in note input
    Notes,
    /// bars selected (a passage), not in note input
    Bars,
    /// a marking of this kind selected (keys.rs's `mark`: slur, artic, clef...)
    Mark(&'static str),
    /// markings boxed (several, with the mouse)
    Marks,
    /// a system or page break's mark selected
    Break,
    /// rubato being recorded
    Rubato,
    /// recorded rubato's result shown
    RubatoResult,
    /// a message shown in the middle of the score
    Said,
    /// anywhere, the score shown or not
    Always,
}

impl When {
    /// what the shortcuts page says of it (empty: nothing to say)
    pub fn text(self) -> &'static str {
        match self {
            When::Editing | When::Always => "",
            When::Input => "In note input",
            When::Nothing => "Nothing selected",
            When::Notes => "Notes selected",
            When::Bars => "Bars selected",
            When::Mark("slur") => "Slur selected",
            When::Mark("tie") => "Tie selected",
            When::Mark("artic") => "Articulation selected",
            When::Mark("clef") => "Clef selected",
            When::Mark("rest") => "Rest selected",
            When::Mark(_) => "Marking selected",
            When::Marks => "Markings boxed",
            When::Break => "Break selected",
            When::Rubato => "Recording rubato",
            When::RubatoResult => "Rubato recorded",
            When::Said => "Message shown",
        }
    }

    /// the editor's state it is (for the tests: keys.rs's answer to a row's presses there)
    pub fn state(self) -> State {
        let on = || State { editing: true, ..State::default() };
        match self {
            When::Editing => on(),
            When::Input => State { input: true, ..on() },
            When::Nothing => on(),
            When::Notes => State { selection: true, ..on() },
            When::Bars => State { selection: true, bars: true, ..on() },
            When::Mark(kind) => State { mark: Some(kind.into()), mark_ev: true, ..on() },
            When::Marks => State { marks: true, ..on() },
            When::Break => State { brk: true, ..on() },
            When::Rubato => State { rubato: true, ..on() },
            When::RubatoResult => State { rubato_result: true, ..on() },
            When::Said => State { said: true, ..on() },
            When::Always => State::default(),
        }
    }
}

/// a shortcut: what the manual knows it by, its keys (a comma between two that do it), what it does (in the
/// infinitive, as the panel's and the manual's Action column has it), when, its
/// group on the shortcuts page; then, for the tests, a key of each (as gfx.getchar gives it, with gfx.mouse_cap's
/// modifiers) and keys.rs's act for it
#[derive(Clone, Copy, Debug)]
pub struct Shortcut {
    pub id: &'static str,
    pub keys: &'static str,
    pub does: &'static str,
    pub when: When,
    pub group: &'static str,
    pub presses: &'static [(i64, i64)],
    pub act: &'static str,
}

/// the groups, in the shortcuts page's order
pub const GROUPS: &[&str] = &["Note input", "Selected notes", "Markings", "Bars", "Selection and clipboard", "View",
                              "The editor", "Rubato and messages"];

const CTRL: i64 = 4;
const SHIFT: i64 = 8;
const ALT: i64 = 16;
/// a letter with Ctrl, as gfx.getchar gives it (Ctrl+A 1 ... Ctrl+Z 26)
const fn ctrl(letter: u8) -> i64 { (letter - b'a' + 1) as i64 }

const fn s(id: &'static str, keys: &'static str, does: &'static str, when: When, group: &'static str,
           presses: &'static [(i64, i64)], act: &'static str) -> Shortcut {
    Shortcut { id, keys, does, when, group, presses, act }
}

use When::*;

/// every shortcut of the score (not those of what's open over it: a dialog, the radial menu, Instrument Setup, a
/// field being typed in)
pub const SHORTCUTS: &[Shortcut] = &[
    // Note input
    s("start_input", "N", "Start note input", Editing, "Note input", &[(b'n' as i64, 0)], "start_input"),
    s("end_input", "N, Esc", "End note input", Input, "Note input", &[(b'n' as i64, 0), (27, 0)], "end_input"),
    s("letter", "A–G", "Enter a note", Input, "Note input", &[(b'c' as i64, 0)], "letter"),
    s("start_letter", "A–G", "Start note input with a note", Notes, "Note input", &[(b'c' as i64, 0)], "start_letter"),
    s("duration", "1–7", "Set the note value: 1 64th, 2 32nd, 3 16th, 4 eighth, 5 quarter, 6 half, 7 whole",
      Input, "Note input", &[(b'5' as i64, 0)], "duration"),
    s("duration_start", "1–7", "Start note input with a note value", Nothing, "Note input", &[(b'5' as i64, 0)], "duration"),
    s("rest", "0", "Enter a rest", Input, "Note input", &[(b'0' as i64, 0)], "rest"),
    s("dot_cycle", ".", "Cycle the dots", Input, "Note input", &[(b'.' as i64, 0)], "dot_cycle"),
    s("grace_next", "/", "Make the next note a grace note", Input, "Note input", &[(b'/' as i64, 0)], "grace_next"),
    s("input_voice", "Ctrl+Alt+1, Ctrl+Alt+2", "Switch to voice 1 or 2", Input, "Note input",
      &[(b'1' as i64, CTRL | ALT), (b'2' as i64, CTRL | ALT)], "input_voice"),
    s("caret", "Left, Right", "Move the input position", Input, "Note input", &[(KEY_LEFT, 0), (KEY_RIGHT, 0)], "caret"),
    // Selected notes
    s("value", "Alt+1–7", "Set the note value", Notes, "Selected notes", &[(b'5' as i64, ALT)], "duration"),
    s("dot_notes", ".", "Dot", Notes, "Selected notes", &[(b'.' as i64, 0)], "dot_notes"),
    s("tuplet", "Ctrl+3, Ctrl+5, Ctrl+6, Ctrl+7", "Make a tuplet", Notes, "Selected notes",
      &[(b'3' as i64, CTRL), (b'5' as i64, CTRL), (b'6' as i64, CTRL), (b'7' as i64, CTRL)], "tuplet"),
    s("tie", "Enter", "Tie", Notes, "Selected notes", &[(13, 0)], "tie"),
    s("steps", "Up, Down", "Move a step", Notes, "Selected notes",
      &[(KEY_UP, 0), (KEY_DOWN, 0)], "steps"),
    s("transpose", "Shift+Up, Shift+Down", "Transpose a semitone", Notes, "Selected notes",
      &[(KEY_UP, SHIFT), (KEY_DOWN, SHIFT)], "transpose"),
    s("transpose_octave", "Ctrl+Up, Ctrl+Down", "Transpose an octave", Notes, "Selected notes",
      &[(KEY_UP, CTRL), (KEY_DOWN, CTRL)], "transpose"),
    s("interval", "2–9", "Add an interval above (2 a second ... 8 an octave)", Notes, "Selected notes",
      &[(b'3' as i64, 0)], "interval"),
    s("interval_below", "Shift+2–9", "Add an interval below", Notes, "Selected notes",
      &[(b'#' as i64, SHIFT)], "interval"),
    s("keep_chord_note", "Ctrl+Shift+1–9", "Select one note of each chord (from the top)", Notes,
      "Selected notes", &[(b'#' as i64, CTRL | SHIFT)], "keep_chord_note"),
    s("set_voice", "Ctrl+Alt+1, Ctrl+Alt+2", "Move to voice 1 or 2", Notes, "Selected notes",
      &[(b'1' as i64, CTRL | ALT), (b'2' as i64, CTRL | ALT)], "set_voice"),
    s("cross", "Ctrl+Shift+Down, Ctrl+Shift+Up", "Cross to the staff below or above", Notes, "Selected notes",
      &[(KEY_DOWN, CTRL | SHIFT), (KEY_UP, CTRL | SHIFT)], "cross"),
    s("flip_stems", "X", "Flip stems", Notes, "Selected notes", &[(b'x' as i64, 0)], "flip_stems"),
    s("add_grace", "/", "Add a grace note", Notes, "Selected notes", &[(b'/' as i64, 0)], "add_grace"),
    s("delete_notes", "Delete, 0", "Delete", Notes, "Selected notes", &[(KEY_DELETE, 0), (8, 0), (b'0' as i64, 0)],
      "delete_notes"),
    // Markings
    s("slur", "S", "Slur", Editing, "Markings", &[(b's' as i64, 0)], "slur"),
    s("crescendo", "H", "Add a crescendo", Editing, "Markings", &[(b'h' as i64, 0)], "hairpin"),
    s("decrescendo", "Shift+H", "Add a decrescendo", Editing, "Markings", &[(b'H' as i64, SHIFT)], "hairpin"),
    s("dynamics_menu", "Ctrl+E", "Add a dynamic", Editing, "Markings", &[(ctrl(b'e'), CTRL)],
      "dynamics_menu"),
    s("pedal", "P", "Pedal down or up", Notes, "Markings",
      &[(b'p' as i64, 0)], "pedal"),
    s("lyric_start", "Ctrl+L", "Type lyrics", Notes, "Markings", &[(ctrl(b'l'), CTRL)], "lyric_start"),
    s("flip_slur", "X", "Flip", Mark("slur"), "Markings", &[(b'x' as i64, 0)], "flip_slur"),
    s("flip_tie", "X", "Flip", Mark("tie"), "Markings", &[(b'x' as i64, 0)], "flip_tie"),
    s("flip_articulations", "X", "Flip", Mark("artic"), "Markings", &[(b'x' as i64, 0)],
      "flip_articulations"),
    s("move_clef", "Left, Right", "Move", Mark("clef"), "Markings",
      &[(KEY_LEFT, 0), (KEY_RIGHT, 0)], "move_clef"),
    s("move_rest", "Up, Down", "Move", Mark("rest"), "Markings",
      &[(KEY_UP, 0), (KEY_DOWN, 0)], "move_rest"),
    s("rest_value", "1–7", "Set the rest's value", Mark("rest"), "Markings", &[(b'5' as i64, 0), (b'5' as i64, ALT)], "duration"),
    s("dot_rest", ".", "Dot the rest", Mark("rest"), "Markings", &[(b'.' as i64, 0)], "dot_notes"),
    s("hide_mark", "Ctrl+Shift+H", "Hide or show", Mark("dyn"), "Markings",
      &[(ctrl(b'h'), CTRL | SHIFT)], "hide_mark"),
    s("hide_marks", "Ctrl+Shift+H", "Hide or show", Marks, "Markings", &[(ctrl(b'h'), CTRL | SHIFT)],
      "hide_marks"),
    s("delete_mark", "Delete", "Delete", Mark("dyn"), "Markings", &[(KEY_DELETE, 0), (8, 0)], "delete_mark"),
    s("delete_marks", "Delete", "Delete", Marks, "Markings", &[(KEY_DELETE, 0), (8, 0)], "delete_marks"),
    // Bars
    s("time", "T", "Change the time signature", Editing, "Bars", &[(b't' as i64, 0)], "bar_hotkey"),
    s("key", "K", "Change the key signature", Editing, "Bars", &[(b'k' as i64, 0)], "bar_hotkey"),
    s("clef", "Q", "Change the clef", Editing, "Bars", &[(b'q' as i64, 0)], "bar_hotkey"),
    s("insert_bar", "Ctrl+Shift+B", "Insert a bar", Editing, "Bars",
      &[(ctrl(b'b'), CTRL | SHIFT)], "insert_bar"),
    s("move_passage", "Left, Right", "Move; with Shift, only the end", Bars, "Bars",
      &[(KEY_LEFT, 0), (KEY_RIGHT, SHIFT)], "move_passage"),
    s("resize", "Alt+Left, Alt+Right", "Narrow or widen; with Shift, finer",
      Bars, "Bars", &[(KEY_LEFT, ALT), (KEY_RIGHT, ALT | SHIFT)], "resize"),
    s("delete_break", "Delete", "Delete", Break, "Bars", &[(KEY_DELETE, 0), (8, 0)],
      "delete_break"),
    // Selection and clipboard
    s("select_all", "Ctrl+A", "Select all", Editing, "Selection and clipboard", &[(ctrl(b'a'), CTRL)], "select_all"),
    s("select_system", "Ctrl+Shift+A", "Select the entire system", Bars, "Selection and clipboard",
      &[(ctrl(b'a'), CTRL | SHIFT)], "select_system"),
    s("select_page", "Ctrl+Alt+A", "Select the entire page", Bars, "Selection and clipboard",
      &[(ctrl(b'a'), CTRL | ALT)], "select_page"),
    s("select_instrument", "Ctrl+Alt+Shift+A", "Select every bar of the instrument", Bars, "Selection and clipboard",
      &[(ctrl(b'a'), CTRL | ALT | SHIFT)], "select_instrument"),
    s("deselect", "Esc", "Deselect", Editing, "Selection and clipboard", &[(27, 0)], "deselect"),
    s("move_selection", "Left, Right", "Select the previous or next note", Notes, "Selection and clipboard",
      &[(KEY_LEFT, 0), (KEY_RIGHT, 0)], "move_selection"),
    s("copy", "Ctrl+C", "Copy", Editing, "Selection and clipboard", &[(ctrl(b'c'), CTRL)], "copy"),
    s("cut", "Ctrl+X", "Cut", Editing, "Selection and clipboard", &[(ctrl(b'x'), CTRL)], "cut"),
    s("paste", "Ctrl+V", "Paste", Editing, "Selection and clipboard", &[(ctrl(b'v'), CTRL)], "paste"),
    s("repeat", "R", "Repeat", Editing, "Selection and clipboard", &[(b'r' as i64, 0)], "repeat"),
    s("cursor_to_selection", "Y", "Move the edit cursor to the selection", Editing,
      "Selection and clipboard", &[(b'y' as i64, 0)], "cursor_to_selection"),
    // View
    s("play", "Space", "Play or stop", Always, "View", &[(32, 0)], "play"),
    s("follow", "F", "Follow playback", Nothing, "View", &[(b'f' as i64, 0)], "follow"),
    s("zoom_in", "+, =", "Zoom in", Always, "View", &[(b'+' as i64, 0), (b'=' as i64, 0)], "zoom"),
    s("zoom_out", "-", "Zoom out", Always, "View", &[(b'-' as i64, 0)], "zoom"),
    s("scroll", "Left, Right, Up, Down", "Scroll", Nothing, "View", &[(KEY_LEFT, 0), (KEY_UP, 0)], "scroll"),
    s("scroll_home", "Home", "Scroll to the start", Always, "View", &[(KEY_HOME, 0)], "scroll_home"),
    s("focus", "Ctrl+F", "Focus on the selected staves", Editing, "View",
      &[(ctrl(b'f'), CTRL)], "focus"),
    s("go_to_bar", "Ctrl+G", "Go to a bar", Editing, "View", &[(ctrl(b'g'), CTRL)], "go_to_bar"),
    // The editor
    s("undo", "Ctrl+Z", "Undo", Always, "The editor", &[(ctrl(b'z'), CTRL)], "undo"),
    s("redo", "Ctrl+Y", "Redo", Always, "The editor", &[(ctrl(b'y'), CTRL)], "redo"),
    s("save", "Ctrl+S", "Save", Always, "The editor", &[(ctrl(b's'), CTRL)], "save"),
    // Rubato and messages
    s("rubato_finish", "Enter", "Apply the rubato", Rubato, "Rubato and messages", &[(13, 0)], "rubato_finish"),
    s("rubato_cancel", "Esc", "Discard the rubato", Rubato, "Rubato and messages", &[(27, 0)], "rubato_finish"),
    s("rubato_keep", "Enter, Esc", "Keep the rubato", RubatoResult, "Rubato and messages", &[(13, 0), (27, 0)], "rubato_keep"),
    s("said_yes", "Enter", "OK, or Yes", Said, "Rubato and messages", &[(13, 0)], "said"),
    s("said_no", "Esc", "No", Said, "Rubato and messages", &[(27, 0)], "said"),
];

/// the shortcut to open and close the editor, which REAPER keeps (View, Shortcut sets it): the manual's
/// `<kbd data-key="toggle">`, as `script` gives it
pub const TOGGLE: &str = "toggle";

/// a shortcut's keys, by its id
pub fn keys_of(id: &str) -> Option<&'static str> { SHORTCUTS.iter().find(|s| s.id == id).map(|s| s.keys) }

/// the shortcuts' file the manual reads (its js/shortcuts.js): every shortcut's keys by its id (the user's, where
/// they gave others: bindings.rs), the system they're named for (none: the browser's) and REAPER's for the editor
/// (none: not set, or not in REAPER)
pub fn script(system: Option<&str>, toggle: Option<&str>, mine: &crate::bindings::Bindings) -> String {
    let keys: Map<String, Value> = SHORTCUTS.iter().map(|s| (s.id.to_owned(), json!(mine.keys(s)))).collect();
    let v = json!({ "system": system, "toggle": toggle, "keys": keys });
    format!("// The keyboard's shortcuts, for keys.js (core/score_core/src/shortcuts.rs's `script`: the editor writes them \
             next to the manual it opens)\nwindow.RAVEL_KEYS = {};\n", serde_json::to_string_pretty(&v).unwrap_or_default())
}

/// a shortcut's keys as the page shows them, before its script names them for the system: each in a `<kbd>`
fn kbd(id: &str, keys: &str) -> String { format!("<kbd data-key=\"{id}\">{keys}</kbd>") }

/// the manual's shortcuts page (manual/src/files/keyboard-shortcuts.md)
pub fn page() -> String {
    let mut out = String::from("# Keyboard shortcuts throughout\n\n\
        <!-- Written from core/score_core/src/shortcuts.rs, by RAVEL_WRITE_MANUAL=1 cargo test -p score_core shortcuts: \
        change the table, not this page. -->\n\n\
        This page lists every key the score answers to, grouped by what it's for. When you open it from Ravel, it \
        names the keys the way your system does, and shows the keys you changed. It also shows the shortcut you set \
        for Ravel in REAPER.\n\n\
        To change a key, click *Settings* on the View tab, then *Shortcuts...*. Click the key, then press the new \
        one. Ranges such as A–G can't be changed.\n\n\
        Dialogs, the radial menu, Instrument Setup and text fields have keys of their own. This page doesn't list \
        them.\n\n\
        ## Opening the editor\n\n\
        | Keys | Action | When |\n|---|---|---|\n");
    out += &format!("| {} | Open or close the editor | In REAPER: set it in *Settings*, then *Shortcuts...* |\n",
                    kbd(TOGGLE, "None set"));
    for g in GROUPS {
        out += &format!("\n## {g}\n\n| Keys | Action | When |\n|---|---|---|\n");
        for s in SHORTCUTS.iter().filter(|s| s.group == *g) {
            out += &format!("| {} | {} | {} |\n", kbd(s.id, s.keys), s.does, s.when.text());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::keys::decide;

    #[test]
    fn each_rows_keys_do_its_act() {
        for s in SHORTCUTS {
            for &(c, cap) in s.presses {
                let act = decide(c, cap, &s.when.state()).act;
                assert_eq!(act[0], json!(s.act), "{} ({}): key {c} with {cap}", s.id, s.keys);
            }
        }
    }

    #[test]
    fn every_act_a_key_does_has_a_row() {
        let acts: BTreeSet<&str> = SHORTCUTS.iter().map(|s| s.act).collect();
        let whens = [Editing, Input, Nothing, Notes, Bars, Mark("slur"), Mark("tie"), Mark("artic"), Mark("clef"), Mark("dyn"), Marks, Break,
                     Rubato, RubatoResult, Said, Always];
        let codes = (0..=255).chain([KEY_LEFT, KEY_RIGHT, KEY_UP, KEY_DOWN, KEY_HOME, KEY_DELETE, 0x75000000 + 233]);
        for c in codes {
            for cap in [0, CTRL, SHIFT, ALT, CTRL | SHIFT, CTRL | ALT, ALT | SHIFT, CTRL | ALT | SHIFT] {
                for w in whens {
                    let act = decide(c, cap, &w.state()).act;
                    let name = act[0].as_str().unwrap_or("");
                    assert!(name == "none" || acts.contains(name), "key {c} with {cap} ({w:?}) does {act}: no shortcut has it");
                }
            }
        }
    }

    #[test]
    fn ids_and_groups() {
        let mut seen = BTreeSet::new();
        for s in SHORTCUTS {
            assert!(seen.insert(s.id), "{}: twice", s.id);
            assert!(GROUPS.contains(&s.group), "{}: no group {}", s.id, s.group);
            assert_eq!(s.keys.split(", ").count(), s.keys.matches(", ").count() + 1);
        }
        assert!(!seen.contains(TOGGLE));
    }

    fn manual() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../../manual") }

    /// a file of the manual as the table writes it: written (RAVEL_WRITE_MANUAL), else the same as it
    fn written(path: &str, want: &str) {
        let at = manual().join(path);
        if std::env::var_os("RAVEL_WRITE_MANUAL").is_some() { std::fs::write(&at, want).unwrap(); return }
        let has = std::fs::read_to_string(&at).unwrap_or_default();
        assert!(has == want, "manual/{path} isn't the table's: RAVEL_WRITE_MANUAL=1 cargo test -p score_core shortcuts");
    }

    #[test]
    fn the_manuals_files() {
        written("src/files/keyboard-shortcuts.md", &page());
        written("js/shortcuts.js", &script(None, None, &Default::default()));
    }

    /// every <kbd data-key="id">keys</kbd> in an entry: a shortcut's, with its keys
    #[test]
    fn the_keys_entries_name() {
        fn mds(dir: &Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() { mds(&p, out) } else if p.extension().is_some_and(|x| x == "md") { out.push(p) }
            }
        }
        let mut files = Vec::new();
        mds(&manual().join("src"), &mut files);
        let mut found = 0;
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            for piece in text.split("<kbd data-key=\"").skip(1) {
                let (id, rest) = piece.split_once("\">").unwrap_or((piece, ""));
                let keys = rest.split_once("</kbd>").map_or(rest, |k| k.0);
                found += 1;
                if id == TOGGLE { continue }
                assert_eq!(keys_of(id), Some(keys), "{}: <kbd data-key=\"{id}\">{keys}</kbd>", f.display());
            }
        }
        assert!(found > SHORTCUTS.len());
    }
}
