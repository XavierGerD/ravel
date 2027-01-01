//! The editor's state, held by the core (score_core/src/editor.rs): the settings the user saved read for a new editor
//! and a switch or the zoom saved when they change; a field set that it can't hold refused; the keys that only change
//! that state (keys.rs); each editor its own, a new one started afresh; the palette's presses decided on it
//! (palette.rs); the bar selection (sel_bars.rs) moved by the arrows, its notes selected; the marking selected found
//! again once the score is laid out again (sel_mark.rs); a tied note's piece; the other selections (sel_other.rs):
//! a box's markings found again, a dynamics row's span letting go of the rest, Esc letting go of some; the ribbon's
//! tab saved; a notice let go in its time, a message over a question (messages.rs). (The dialog in the view, the
//! banner, the Setups and the radial menu as the user has them: view_dialogs.rs, banner_messages.rs, setup.rs,
//! radial.rs.)
use crate::common;
use common::*;

/// six bars of a flute's quarters, the page view
fn six_bars() -> Project {
    let notes: Vec<N> = (0..24).map(|i| n(i * Q, (i + 1) * Q, 72 + (i % 4 % 3) as i32)).collect();
    flute(12.0, &notes).setting("page", "1")
}
fn session_of(p: Project) -> Session { let s = Session::new(p); s.idle(3); s }
fn session() -> Session { session_of(six_bars()) }

/// a field set as the script would: whether it was kept, and what the core says when it wasn't
fn try_set(s: &Session, k: &str, v: f64, kind: i32) -> Result<(), String> {
    s.front();
    if unsafe { score_ffi::ScoreCore_EditorSet(c(k).as_ptr(), v, kind, s.id as i32) } != 0 { return Ok(()) }
    Err(unsafe { text(score_ffi::ScoreCore_Error()) })
}
/// the bars selected, "first-last" (from 0), "none" for none
fn bars(s: &Session) -> String {
    let b = s.st()["sel_bars"].clone();
    if b.is_null() { return "none".into() }
    format!("{}-{}", b["a"]["bar"], b["b"]["bar"])
}
/// the bar of each note selected (from 0)
fn bars_selected(s: &Session) -> Vec<i64> { s.selected(0).iter().map(|t| t / (4 * Q)).collect() }

#[test]
fn a_new_editor_reads_the_users_settings() {
    let _one = alone();
    let s = session_of(six_bars().setting("space", "12").setting("show_diff", "1").setting("palette", "0"));
    let st = s.st();
    assert_eq!((num(&st["sp"]), &st["show_diff"], &st["palette"], &st["follow"]), (12.0, &json!(true), &json!(false), &json!(true)),
               "the zoom and the switches as saved, Follow as it is by default: {st}");
    assert_eq!(st["radial_menu"], false, "the radial menu off, as the tests save it");
}

#[test]
fn f_turns_follow_and_saves_it() {
    let _one = alone();
    let s = session();
    s.typed("f");
    assert_eq!((s.st()["follow"].clone(), s.setting("follow")), (json!(false), "0".into()), "F: Follow playback off, saved");
    s.typed("f");
    assert_eq!((s.st()["follow"].clone(), s.setting("follow")), (json!(true), "1".into()), "F again: on");
}

#[test]
fn plus_zooms_and_saves_the_zoom() {
    let _one = alone();
    let s = session();
    let sp0 = s.space();
    s.typed("+");
    let sp = s.space();
    assert!(sp > sp0, "zoomed in: {sp0} to {sp}");
    let saved: f64 = s.setting("space").parse().unwrap_or_else(|_| panic!("saved: {:?}", s.setting("space")));
    assert!(near_by(saved, sp, 1e-9), "saved as the user's zoom: {saved} for {sp}");
}

#[test]
fn a_field_kept_or_refused() {
    let _one = alone();
    let s = session();
    let (y, sp) = (num(&s.st()["scroll_y"]), s.space());
    s.set("scroll_y", json!(y + 40.0));
    s.set("sp", json!(sp * 1.5));
    s.idle(2);
    assert_eq!((num(&s.st()["scroll_y"]), s.space()), (y + 40.0, sp * 1.5), "scrolled and zoomed: kept");

    s.set("input", json!(true));
    s.set("caret", json!(1920));
    s.set("tuplet", json!(3));
    s.set("grace_next", json!(true));
    s.idle(1);
    let st = s.st();
    assert_eq!((&st["input"], &st["caret"], &st["tuplet"], &st["grace_next"]), (&json!(true), &json!(1920.0), &json!(3.0), &json!(true)), "note input's: {st}");
    s.set("caret", Value::Null);
    s.set("tuplet", Value::Null);
    s.set("input", json!(false));
    assert!(s.st()["caret"].is_null() && s.st()["tuplet"].is_null(), "let go: none");

    let e = try_set(&s, "sp", 1.0, 2).unwrap_err();
    assert!(e.contains("sp can't be"), "a number's field given a switch: refused ({e})");
    assert_eq!(s.space(), sp * 1.5, "...and not kept");
    let e = try_set(&s, "sp", 0.0, 0).unwrap_err();
    assert!(e.contains("sp can't be"), "...given none: refused ({e})");
    let e = try_set(&s, "nothing_of_the_kind", 1.0, 1).unwrap_err();
    assert!(e.contains("no field"), "a field it hasn't: refused ({e})");
}

#[test]
fn the_keys_of_note_input_and_scrolling() {
    let _one = alone();
    let s = session();
    s.set("input", json!(true));
    s.set("dots", json!(0));
    s.typed("..");
    assert_eq!(s.st()["dots"], 2.0, "in note input, '.' twice: two dots");
    s.typed("/");
    assert_eq!(s.st()["grace_next"], true, "'/': a grace note next");
    s.key(ESC);
    assert_eq!((s.st()["input"].clone(), s.st()["dots"].clone()), (json!(false), json!(0.0)), "Esc: note input ended, no dot");
    let y0 = num(&s.st()["scroll_y"]);
    s.keys(&[DOWN]);
    assert!(num(&s.st()["scroll_y"]) > y0, "the down arrow, nothing selected: scrolled down");
}

#[test]
fn each_editor_its_own_state() {
    let _one = alone();
    let s = session();
    s.set("caret", json!(960));
    let s2 = session();
    assert!(s2.st()["caret"].is_null(), "a new editor: started afresh, no caret left over");
    s.set("input", json!(true));
    s.set("dots", json!(0));
    s.typed(".");
    s2.typed(".");
    assert_eq!((s.st()["dots"].clone(), s.st()["input"].clone(), s2.st()["input"].clone()), (json!(1.0), json!(true), json!(false)),
               "side by side: one dotted once in note input, the other's '.' not in note input, its own");
}

#[test]
fn the_palette_decides_on_the_state() {
    let _one = alone();
    let s = session();
    s.palette(1, 2, 2);
    assert_eq!((s.st()["input"].clone(), s.st()["dur"].clone()), (json!(true), json!(480.0)), "an eighth, nothing selected: note input with it");
    s.palette(1, 5, 2);
    s.palette(1, 6, 2);
    s.palette(1, 5, 1);
    let st = s.st();
    assert_eq!((&st["tuplet"], &st["voice"], &st["dots"]), (&json!(3.0), &json!(2.0), &json!(1.0)), "the triplet, voice 2 and a dot for the next notes");
    s.palette(1, 5, 2);
    assert!(s.st()["tuplet"].is_null(), "the triplet again: off");
    s.key(ESC);
    s.pick(0);
    s.palette(1, 1, 2);
    let first = s.notes()[0];
    assert_eq!(first.e - first.s, 2 * Q, "a note selected, the half pressed: the note a half");
    assert_eq!((s.st()["dots"].clone(), s.st()["input"].clone()), (json!(0.0), json!(false)), "...the dots cleared, not in note input");
}

#[test]
fn the_bars_selected_moved_by_the_arrows() {
    let _one = alone();
    let s = session();
    s.select_bars((1, 1), (1, 1));
    assert_eq!(bars(&s), "1-1", "set by staff and bar");
    s.keys(&[RIGHT]);
    assert_eq!((bars(&s), bars_selected(&s)), ("2-2".into(), vec![2; 4]), "Right: a bar on, its notes (bar 3's) selected");
    s.keys_with(&[LEFT], SHIFT);
    assert_eq!((bars(&s), bars_selected(&s)), ("2-1".into(), vec![1, 1, 1, 1, 2, 2, 2, 2]), "Shift+Left: its end back past its anchor, bars 2 and 3 selected");
    s.select_bars((1, 5), (1, 5));
    s.keys(&[RIGHT]);
    assert_eq!(bars(&s), "5-5", "Right on the last bar: not moved");
    s.no_bars();
    assert_eq!(bars(&s), "none", "cleared: none");

    let op = c(&json!({ "id": s.id, "op": "set", "a": { "key": "x", "bar": 0 }, "b": { "key": "x", "bar": 0 } }).to_string());
    assert!(unsafe { score_ffi::ScoreCore_EditorBars(op.as_ptr()) }.is_null(), "set by key: refused");
    assert!(unsafe { text(score_ffi::ScoreCore_Error()) }.contains("no staff"), "...staves by their place");

    s.act("select_staves", json!({ "s1": 1, "s2": 1 }));
    s.idle(2);
    assert_eq!((bars(&s), s.selected(0).len()), ("0-5".into(), 24), "Select more (staff 1, every bar): every bar, all its notes selected");
    s.piano_roll(0, |v| v[2].sel = false);
    assert_eq!(bars(&s), "none", "a note let go some other way: the passage ends");
}

#[test]
fn the_marking_selected_found_again() {
    let _one = alone();
    let mut p = six_bars();
    p.tracks[0].items[0].ccs = vec![cc(0, 11, 96), cc(7680, 11, 40)];
    let s = session_of(p);
    let dyns = s.marks_of("dyn");
    assert_eq!(dyns.len(), 2, "two dynamics");
    s.select_mark(&dyns[1]);
    assert_eq!(s.st()["sel_mark"], dyns[1]["i"], "the second one selected: its place kept");

    s.piano_roll(0, |v| v[0].p = 60);
    let i = s.st()["sel_mark"].clone();
    let m = s.marks(json!({})).into_iter().find(|m| m["i"] == i).unwrap_or_else(|| panic!("no marking {i}"));
    assert_eq!((str_of(&m["kind"]), num(&m["tick"])), ("dyn".into(), 7680.0), "laid out again: the same dynamic found in the new layout");

    call!(ScoreCore_EditorMark, json!({ "id": s.id, "op": "set" }));
    assert!(s.st()["sel_mark"].is_null(), "set to none: none");
    let op = c(&json!({ "id": s.id, "op": "set", "i": 0 }).to_string());
    assert!(unsafe { score_ffi::ScoreCore_EditorMark(op.as_ptr()) }.is_null(), "a place not the layout's: refused");

    s.set("piece_tick", json!(960));
    assert_eq!(s.st()["piece_tick"], 960.0, "a tied note's piece: its tick kept");
    s.set("piece_tick", Value::Null);
    assert!(s.st()["piece_tick"].is_null(), "...set to none: none");
}

/// the dynamics at 0 and 7680 of six_bars
fn two_dynamics() -> Session {
    let mut p = six_bars();
    p.tracks[0].items[0].ccs = vec![cc(0, 11, 96), cc(7680, 11, 40)];
    session_of(p)
}

#[test]
fn the_other_selections() {
    let _one = alone();
    let s = two_dynamics();
    let dyns = s.marks_of("dyn");
    s.select_mark(&dyns[0]);
    s.sel(json!({ "op": "marks", "is": [dyns[0]["i"], dyns[1]["i"]] }));
    assert!(list(&s.st()["sel_marks"]).len() == 2 && s.st()["sel_mark"].is_null(), "a box's markings: both kept, the marking selected let go");

    s.piano_roll(0, |v| v[0].p = 60);
    let is = list(&s.st()["sel_marks"]);
    let ticks: Vec<f64> = s.marks(json!({})).iter().filter(|m| is.contains(&m["i"])).map(|m| num(&m["tick"])).collect();
    assert_eq!(ticks, [0.0, 7680.0], "laid out again: both found again in the new layout");

    s.select_bars((1, 0), (1, 0));
    s.sel(json!({ "op": "dyn_span", "staff": 1, "t1": 0, "t2": 960, "voice": 1, "y": 3 }));
    let st = s.st();
    assert!(st["sel_marks"].is_null() && st["sel_bars"].is_null() && st["dyn_span"]["t2"] == 960.0, "a span in a dynamics row: the markings and the bars let go: {st}");

    s.sel(json!({ "op": "anchor", "staff": 1, "tick": 480 }));
    s.sel(json!({ "op": "barline", "m": 1, "staff": 1 }));
    s.sel(json!({ "op": "break", "bar": 2 }));
    s.key(ESC);
    let st = s.st();
    assert!(st["dyn_span"].is_null() && st["sel_barline"].is_null(), "Esc: the span and the barline let go: {st}");
    assert_eq!((num(&st["anchor"]["tick"]), num(&st["sel_break"])), (480.0, 2.0), "...the anchor and the break's mark kept");

    let op = c(&json!({ "id": s.id, "op": "marks", "is": [999] }).to_string());
    assert!(unsafe { score_ffi::ScoreCore_EditorSel(op.as_ptr()) }.is_null(), "markings that aren't the layout's: refused");
}

#[test]
fn the_ribbon_tab_saved() {
    let _one = alone();
    let s = session();
    s.click(s.button("tab:score").expect("the Score tab"));
    assert_eq!((str_of(&s.st()["ribbon_tab"]), s.setting("ribbon_tab")), ("score".into(), "score".into()), "the Score tab pressed: shown, saved as the user's");
    s.tab("view");
    assert_eq!((str_of(&s.st()["ribbon_tab"]), s.setting("ribbon_tab")), ("view".into(), "view".into()), "another shown: saved");
}

#[test]
fn a_notice_let_go_in_its_time() {
    let _one = alone();
    let s = session();
    s.keys_with(&[6], CTRL);
    let said = s.notice().unwrap_or_default();
    assert!(said.contains("Focus on staves"), "Ctrl+F, nothing selected: said why ({said:?})");
    s.win(|w| w.now += 4.0);
    s.idle(2);
    assert_eq!(s.notice(), None, "let go once its time is past");
}

#[test]
fn a_message_over_a_question() {
    let _one = alone();
    let s = session();
    let say = |op: Value| { let mut op = op; op["id"] = json!(s.id); call!(ScoreCore_EditorSay, op); s.idle(1) };
    let ask = || say(json!({ "op": "say", "text": "Replace it?", "yes": "Replace", "act": "setting", "facts": { "name": "perf_log" } }));
    ask();
    say(json!({ "op": "say", "text": "Something else." }));
    assert_eq!(s.said().as_deref(), Some("Replace it?"), "a short message: a toast, the question kept");
    s.keys(&[ESC]);
    ask();
    say(json!({ "op": "say", "text": "Something else,\non two lines." }));
    assert_eq!(s.said().as_deref(), Some("Something else,\non two lines."), "a long one: in the question's place");
    s.keys(&[ENTER]);
    assert!(s.said().is_none() && s.setting("perf_log") != "1", "...Enter answers it, the question's yes not done");
}
