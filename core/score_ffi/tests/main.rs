//! The core's tests, one executable for all of them (Cargo.toml: autotests = false): each file here is a module of it,
//! and links the core once, not once a file (a file its own executable was some 50 MB, each, in target/). A test file
//! added here is added below as well: `every_file_is_in_it` fails until it is. Its own test from the command line:
//! `cargo test <file>::` (or `cargo test <file>::<test>`).
mod common;

mod actions_whole;
mod asks;
mod banner_messages;
mod bar_tempo_acts;
mod bar_transpose_staves;
mod beam_drags;
mod beams_across;
mod clear_formatting;
mod clef_drags;
mod collect;
mod copy_acts;
mod core_reads;
mod cues;
mod custom_markings;
mod drags_live;
mod drawn;
mod driver;
mod drops_deletes;
mod drums;
mod dynamics_at;
mod edit_across;
mod edit_bars;
mod edit_copy;
mod edit_hands;
mod edit_heard;
mod edit_input;
mod edit_layer;
mod edit_marks;
mod edit_mouse;
mod edit_notes;
mod edit_pages;
mod edit_pieces;
mod edit_slurs;
mod edit_sync;
mod edit_tempo;
mod edit_ties;
mod edit_values;
mod edit_voices;
mod editor_state;
mod editor_views;
mod export_dialog;
mod file_host;
mod frames;
mod hidden_staves;
mod host_extras;
mod input_acts;
mod item_extents;
mod lanes;
mod launcher;
mod lyrics_typed;
mod make_system;
mod mark_acts;
mod marking_layout;
mod menu_acts;
mod midi_lanes;
mod mouse_frames;
mod moved_bars;
mod musicxml_in;
mod native_menus;
mod note_value_acts;
mod noted_steps;
mod optimize_layout;
mod own_window;
mod pages;
mod parts;
mod profile_files;
mod profile_settings;
mod profile_share;
mod radial;
mod repeated_bars;
mod repeats;
mod rest_moves;
mod rest_values;
mod rubato_result;
mod score_menus;
mod setup;
mod shortcuts_panel;
mod stem_flips;
mod stem_lifts;
mod tab_menus;
mod take_acts;
mod tempo_edits;
mod text_hairpins;
mod time_symbols;
mod transposition;
mod two_voices;
mod undo_steps;
mod unmeasured;
mod video;
mod view_dialogs;
mod window;

/// (a file not named above would be compiled by nothing, and its tests never run)
#[test]
fn every_file_is_in_it() {
    let listed: Vec<&str> = include_str!("main.rs").lines().filter_map(|l| l.strip_prefix("mod ")?.strip_suffix(';')).collect();
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    let mut missing: Vec<String> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|f| Some(f.strip_suffix(".rs")?.to_string())).filter(|f| f != "main" && !listed.contains(&f.as_str())).collect();
    missing.sort();
    assert!(missing.is_empty(), "test files not in tests/main.rs (a `mod <file>;` each, and `use crate::common;` in place of `mod common;`): {missing:?}");
}
