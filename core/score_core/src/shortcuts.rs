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
            When::Mark("slur") => "A slur selected",
            When::Mark("artic") => "A note's articulation selected",
            When::Mark("clef") => "A clef selected",
            When::Mark("rest") => "A rest selected",
            When::Mark(_) => "A marking selected",
            When::Marks => "Markings boxed",
            When::Break => "A system or page break selected",
            When::Rubato => "Recording rubato",
            When::RubatoResult => "Recorded rubato shown",
            When::Said => "A message shown",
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

/// a shortcut: what the manual knows it by, its keys (a comma between two that do it), what it does, when, its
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
    s("start_input", "N", "Starts note input at the selection", Editing, "Note input", &[(b'n' as i64, 0)], "start_input"),
    s("end_input", "N, Esc", "Ends note input", Input, "Note input", &[(b'n' as i64, 0), (27, 0)], "end_input"),
    s("letter", "A–G", "Enters that note", Input, "Note input", &[(b'c' as i64, 0)], "letter"),
    s("start_letter", "A–G", "Starts note input there, with that note", Notes, "Note input", &[(b'c' as i64, 0)], "start_letter"),
    s("duration", "1–7", "The value of the notes entered next: 1 a 64th, 2 a 32nd, 3 a 16th, 4 an eighth, 5 a quarter, 6 a half, 7 a whole",
      Input, "Note input", &[(b'5' as i64, 0)], "duration"),
    s("duration_start", "1–7", "Starts note input with that value", Nothing, "Note input", &[(b'5' as i64, 0)], "duration"),
    s("rest", "0", "Enters a rest", Input, "Note input", &[(b'0' as i64, 0)], "rest"),
    s("dot_cycle", ".", "A dot on the notes entered next; again, two; again, none", Input, "Note input", &[(b'.' as i64, 0)], "dot_cycle"),
    s("grace_next", "/", "The next note entered is a grace note", Input, "Note input", &[(b'/' as i64, 0)], "grace_next"),
    s("input_voice", "Ctrl+Alt+1, Ctrl+Alt+2", "The notes entered next go in voice 1 or 2", Input, "Note input",
      &[(b'1' as i64, CTRL | ALT), (b'2' as i64, CTRL | ALT)], "input_voice"),
    s("caret", "Left, Right", "Moves where the next note goes", Input, "Note input", &[(KEY_LEFT, 0), (KEY_RIGHT, 0)], "caret"),
    // Selected notes
    s("value", "Alt+1–7", "Gives the selected notes that value", Notes, "Selected notes", &[(b'5' as i64, ALT)], "duration"),
    s("dot_notes", ".", "Dots the selected notes", Notes, "Selected notes", &[(b'.' as i64, 0)], "dot_notes"),
    s("tuplet", "Ctrl+3, Ctrl+5, Ctrl+6, Ctrl+7", "Makes the selected notes a tuplet of 3, 5, 6 or 7", Notes, "Selected notes",
      &[(b'3' as i64, CTRL), (b'5' as i64, CTRL), (b'6' as i64, CTRL), (b'7' as i64, CTRL)], "tuplet"),
    s("tie", "Enter", "Ties the selected notes to the next", Notes, "Selected notes", &[(13, 0)], "tie"),
    s("steps", "Up, Down", "Moves the selected notes a step up or down, in the key", Notes, "Selected notes",
      &[(KEY_UP, 0), (KEY_DOWN, 0)], "steps"),
    s("transpose", "Shift+Up, Shift+Down", "Transposes the selected notes a semitone up or down", Notes, "Selected notes",
      &[(KEY_UP, SHIFT), (KEY_DOWN, SHIFT)], "transpose"),
    s("transpose_octave", "Ctrl+Up, Ctrl+Down", "Transposes the selected notes an octave up or down", Notes, "Selected notes",
      &[(KEY_UP, CTRL), (KEY_DOWN, CTRL)], "transpose"),
    s("interval", "2–9", "Adds a note that interval above each selected chord: 2 a second ... 8 an octave", Notes, "Selected notes",
      &[(b'3' as i64, 0)], "interval"),
    s("interval_below", "Shift+2–9", "Adds a note that interval below each selected chord", Notes, "Selected notes",
      &[(b'#' as i64, SHIFT)], "interval"),
    s("keep_chord_note", "Ctrl+Shift+1–9", "Keeps only that note of each selected chord selected, counted from the top", Notes,
      "Selected notes", &[(b'#' as i64, CTRL | SHIFT)], "keep_chord_note"),
    s("set_voice", "Ctrl+Alt+1, Ctrl+Alt+2", "Puts the selected notes in voice 1 or 2", Notes, "Selected notes",
      &[(b'1' as i64, CTRL | ALT), (b'2' as i64, CTRL | ALT)], "set_voice"),
    s("cross", "Ctrl+Shift+Down, Ctrl+Shift+Up", "Crosses the selected notes to the staff below or above", Notes, "Selected notes",
      &[(KEY_DOWN, CTRL | SHIFT), (KEY_UP, CTRL | SHIFT)], "cross"),
    s("flip_stems", "X", "Turns the selected notes' stems over", Notes, "Selected notes", &[(b'x' as i64, 0)], "flip_stems"),
    s("add_grace", "/", "Adds a grace note before the selected note", Notes, "Selected notes", &[(b'/' as i64, 0)], "add_grace"),
    s("delete_notes", "Delete, 0", "Deletes the selected notes", Notes, "Selected notes", &[(KEY_DELETE, 0), (8, 0), (b'0' as i64, 0)],
      "delete_notes"),
    // Markings
    s("slur", "S", "Slurs the selected notes", Editing, "Markings", &[(b's' as i64, 0)], "slur"),
    s("crescendo", "H", "A crescendo under the selected notes", Editing, "Markings", &[(b'h' as i64, 0)], "hairpin"),
    s("decrescendo", "Shift+H", "A decrescendo under the selected notes", Editing, "Markings", &[(b'H' as i64, SHIFT)], "hairpin"),
    s("dynamics_menu", "Ctrl+E", "A dynamic for the selected notes, from a menu", Editing, "Markings", &[(ctrl(b'e'), CTRL)],
      "dynamics_menu"),
    s("pedal", "P", "The pedal down over the selected notes, or up again where they all have it", Notes, "Markings",
      &[(b'p' as i64, 0)], "pedal"),
    s("lyric_start", "Ctrl+L", "Types lyrics from the selected note", Notes, "Markings", &[(ctrl(b'l'), CTRL)], "lyric_start"),
    s("flip_slur", "X", "Turns the selected slur over", Mark("slur"), "Markings", &[(b'x' as i64, 0)], "flip_slur"),
    s("flip_articulations", "X", "Turns the selected note's articulations over", Mark("artic"), "Markings", &[(b'x' as i64, 0)],
      "flip_articulations"),
    s("move_clef", "Left, Right", "Moves the selected clef to the note before or after", Mark("clef"), "Markings",
      &[(KEY_LEFT, 0), (KEY_RIGHT, 0)], "move_clef"),
    s("move_rest", "Up, Down", "Moves the selected rest up or down a line or a space", Mark("rest"), "Markings",
      &[(KEY_UP, 0), (KEY_DOWN, 0)], "move_rest"),
    s("hide_mark", "Ctrl+Shift+H", "Hides the selected marking, or shows it again", Mark("dyn"), "Markings",
      &[(ctrl(b'h'), CTRL | SHIFT)], "hide_mark"),
    s("hide_marks", "Ctrl+Shift+H", "Hides the boxed markings, or shows them again", Marks, "Markings", &[(ctrl(b'h'), CTRL | SHIFT)],
      "hide_marks"),
    s("delete_mark", "Delete", "Deletes the selected marking", Mark("dyn"), "Markings", &[(KEY_DELETE, 0), (8, 0)], "delete_mark"),
    s("delete_marks", "Delete", "Deletes the boxed markings", Marks, "Markings", &[(KEY_DELETE, 0), (8, 0)], "delete_marks"),
    // Bars
    s("time", "T", "The time signature menu of the bar after the selected barline, else of the selected note's bar or the edit \
      cursor's", Editing, "Bars", &[(b't' as i64, 0)], "bar_hotkey"),
    s("key", "K", "The key signature menu of the bar after the selected barline, else of the selected note's bar or the edit \
      cursor's", Editing, "Bars", &[(b'k' as i64, 0)], "bar_hotkey"),
    s("clef", "Q", "The clef menu, at the selected note or the selected bars' start", Editing, "Bars", &[(b'q' as i64, 0)], "bar_hotkey"),
    s("insert_bar", "Ctrl+Shift+B", "An empty bar after the selected bars, else after the edit cursor's", Editing, "Bars",
      &[(ctrl(b'b'), CTRL | SHIFT)], "insert_bar"),
    s("move_passage", "Left, Right", "Moves the selected bars a bar on; with Shift, only their end", Bars, "Bars",
      &[(KEY_LEFT, 0), (KEY_RIGHT, SHIFT)], "move_passage"),
    s("resize", "Alt+Left, Alt+Right", "Makes the selected bars, else the edit cursor's, narrower or wider; with Shift, finer",
      Bars, "Bars", &[(KEY_LEFT, ALT), (KEY_RIGHT, ALT | SHIFT)], "resize"),
    s("delete_break", "Delete", "Takes out the selected system or page break", Break, "Bars", &[(KEY_DELETE, 0), (8, 0)],
      "delete_break"),
    // Selection and clipboard
    s("select_all", "Ctrl+A", "Selects every bar of every staff", Editing, "Selection and clipboard", &[(ctrl(b'a'), CTRL)], "select_all"),
    s("deselect", "Esc", "Selects nothing", Editing, "Selection and clipboard", &[(27, 0)], "deselect"),
    s("move_selection", "Left, Right", "Selects the note before or after", Notes, "Selection and clipboard",
      &[(KEY_LEFT, 0), (KEY_RIGHT, 0)], "move_selection"),
    s("copy", "Ctrl+C", "Copies the selection", Editing, "Selection and clipboard", &[(ctrl(b'c'), CTRL)], "copy"),
    s("cut", "Ctrl+X", "Cuts the selection", Editing, "Selection and clipboard", &[(ctrl(b'x'), CTRL)], "cut"),
    s("paste", "Ctrl+V", "Pastes over the selected bar, note or rest", Editing, "Selection and clipboard", &[(ctrl(b'v'), CTRL)], "paste"),
    s("repeat", "R", "Repeats the selection after itself", Editing, "Selection and clipboard", &[(b'r' as i64, 0)], "repeat"),
    s("cursor_to_selection", "Y", "The edit cursor to the selection's start (while playing, playback jumps there)", Editing,
      "Selection and clipboard", &[(b'y' as i64, 0)], "cursor_to_selection"),
    // View
    s("play", "Space", "Plays or stops", Always, "View", &[(32, 0)], "play"),
    s("follow", "F", "Follows playback, or stops following it", Nothing, "View", &[(b'f' as i64, 0)], "follow"),
    s("zoom_in", "+, =", "Zooms in", Always, "View", &[(b'+' as i64, 0), (b'=' as i64, 0)], "zoom"),
    s("zoom_out", "-", "Zooms out", Always, "View", &[(b'-' as i64, 0)], "zoom"),
    s("scroll", "Left, Right, Up, Down", "Scrolls the pages", Nothing, "View", &[(KEY_LEFT, 0), (KEY_UP, 0)], "scroll"),
    s("scroll_home", "Home", "Scrolls back to the start", Always, "View", &[(KEY_HOME, 0)], "scroll_home"),
    s("focus", "Ctrl+F", "Focuses on the staves with something selected, or shows them all again", Editing, "View",
      &[(ctrl(b'f'), CTRL)], "focus"),
    s("go_to_bar", "Ctrl+G", "Goes to a bar", Editing, "View", &[(ctrl(b'g'), CTRL)], "go_to_bar"),
    // The editor
    s("undo", "Ctrl+Z", "Undoes", Always, "The editor", &[(ctrl(b'z'), CTRL)], "undo"),
    s("redo", "Ctrl+Y", "Redoes", Always, "The editor", &[(ctrl(b'y'), CTRL)], "redo"),
    s("save", "Ctrl+S", "Saves", Always, "The editor", &[(ctrl(b's'), CTRL)], "save"),
    // Rubato and messages
    s("rubato_finish", "Enter", "Ends recording rubato, and applies it", Rubato, "Rubato and messages", &[(13, 0)], "rubato_finish"),
    s("rubato_cancel", "Esc", "Ends recording rubato, without it", Rubato, "Rubato and messages", &[(27, 0)], "rubato_finish"),
    s("rubato_keep", "Enter, Esc", "Keeps the rubato recorded", RubatoResult, "Rubato and messages", &[(13, 0), (27, 0)], "rubato_keep"),
    s("said_yes", "Enter", "OK, or yes to its question", Said, "Rubato and messages", &[(13, 0)], "said"),
    s("said_no", "Esc", "No to its question", Said, "Rubato and messages", &[(27, 0)], "said"),
];

/// the shortcut to open and close the editor, which REAPER keeps (View, Shortcut sets it): the manual's
/// `<kbd data-key="toggle">`, as `script` gives it
pub const TOGGLE: &str = "toggle";

/// a shortcut's keys, by its id
pub fn keys_of(id: &str) -> Option<&'static str> { SHORTCUTS.iter().find(|s| s.id == id).map(|s| s.keys) }

/// the shortcuts' file the manual reads (its js/shortcuts.js): every shortcut's keys by its id, the system they're
/// named for (none: the browser's) and REAPER's for the editor (none: not set, or not in REAPER)
pub fn script(system: Option<&str>, toggle: Option<&str>) -> String {
    let keys: Map<String, Value> = SHORTCUTS.iter().map(|s| (s.id.to_owned(), json!(s.keys))).collect();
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
        names the keys the way your system does. It also shows the shortcut you set for Ravel in REAPER.\n\n\
        Dialogs, the radial menu, Instrument Setup and text fields have keys of their own. This page doesn't list \
        them.\n\n\
        ## Opening the editor\n\n\
        | Keys | What it does | When |\n|---|---|---|\n");
    out += &format!("| {} | Opens or closes the Score Editor | In REAPER: set it with *Shortcut* on the View tab |\n",
                    kbd(TOGGLE, "None set"));
    for g in GROUPS {
        out += &format!("\n## {g}\n\n| Keys | What it does | When |\n|---|---|---|\n");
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
        let whens = [Editing, Input, Nothing, Notes, Bars, Mark("slur"), Mark("artic"), Mark("clef"), Mark("dyn"), Marks, Break,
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
        written("js/shortcuts.js", &script(None, None));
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
