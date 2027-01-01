//! The actions done whole by the core (actions.rs, ScoreCore_EditorAct): what they write, their undo step, the notice
//! said. Alt+Right with no bar selected widens the edit cursor's bar; Filter by on the bars selected, then the score's;
//! those markings hidden and shown in a step each; a layout action keeping the bars selected and their notes; nothing
//! done with no score, an error for an action it doesn't know; a bar whose first note is played early keeping its
//! markings.
use crate::common;
use common::*;

fn six_bars(ccs: &[C]) -> Session {
    let notes: Vec<N> = (0..24).map(|i| n(i * Q, (i + 1) * Q, 72 + (i % 4 % 3) as i32)).collect();
    let mut p = flute(12.0, &notes).setting("page", "1");
    p.tracks[0].items[0].ccs = ccs.to_vec();
    let s = Session::new(p);
    s.idle(3);
    s
}
fn boxed(s: &Session) -> usize { list(&s.st()["sel_marks"]).len() }
fn filter(s: &Session, kind: &str) { s.act("filter", json!({ "filter": kind })); s.idle(1) }

#[test]
fn alt_right_widens_the_edit_cursors_bar() {
    let _one = alone();
    let s = six_bars(&[]);
    s.h.set_edit_cursor(3.0, false, false);
    s.keys_with(&[RIGHT], ALT);
    let w = s.data("bar_widths");
    assert!(w.starts_with("4:1.") && !w.contains(';'), "bar 2 (from quarter 4) wider, that one alone: {w:?}");
}

#[test]
fn filter_by_and_hide_them() {
    let _one = alone();
    let s = six_bars(&[cc(0, 11, 40), cc(4800, 11, 96)]);
    s.select_bars((1, 0), (1, 0));
    filter(&s, "dynamics");
    assert_eq!((s.notice(), boxed(&s), s.st()["sel_bars"].is_null()), (Some("Selected 1 dynamics in the selected bars.".into()), 1, true),
               "the selected bars' dynamics alone, the bars let go, the notice said");
    filter(&s, "dynamics");
    assert_eq!(boxed(&s), 2, "with no bars: the score's");
    s.keys_with(&[8], CTRL | SHIFT);
    s.idle(3);
    assert_eq!((boxed(&s), s.data("hidden_marks").split('\n').count(), s.last_undo()), (2, 2, "hide 2 markings".into()), "Ctrl+Shift+H: all hidden in one step, still selected");
    s.keys_with(&[8], CTRL | SHIFT);
    s.idle(3);
    assert_eq!((s.data("hidden_marks"), s.last_undo()), (String::new(), "show 2 markings".into()), "again: all shown");
}

#[test]
fn a_layout_action_keeps_the_bars_and_their_notes() {
    let _one = alone();
    let s = six_bars(&[]);
    s.piano_roll(0, |v| for n in v.iter_mut() { n.sel = true });
    s.select_bars((1, 1), (1, 1));
    s.act("fit", json!({}));
    s.idle(3);
    assert!(!s.st()["sel_bars"].is_null() && s.notes().iter().any(|n| n.sel) && s.st()["reselect"] != true,
            "they stay selected, their notes selected again once it's laid out (asked once): {}", s.st());
}

#[test]
fn no_score_nothing_done() {
    let _one = alone();
    let s = Session::new(project(vec![]));
    s.idle(3);
    let before = (s.data("breaks"), s.undo());
    for (act, facts) in [("clear", json!({})), ("make_system", json!({ "m1": 0, "m2": 0 })), ("bar_width", json!({ "by": 2 }))] {
        assert_ne!(s.act(act, facts)["edited"], true, "{act}: nothing done");
    }
    assert_eq!((s.data("breaks"), s.undo()), before, "nothing written");
    let op = c(&json!({ "op": "act", "act": "nothing such", "facts": {}, "id": s.id }).to_string());
    assert!(unsafe { score_ffi::app::ScoreCore_App(op.as_ptr()) }.is_null(), "an action it doesn't know: refused");
    assert!(unsafe { text(score_ffi::ScoreCore_Error()) }.contains("no action"));
}

#[test]
fn a_bar_whose_first_note_is_played_early() {
    let _one = alone();
    let s = Session::new(flute(8.0, &[n(0, Q, 60).vel(80), n(3821, 4800, 62).vel(80).sel(), n(4800, 5760, 64).vel(80).sel()]));
    s.idle(3);
    s.act("slur", json!({}));
    s.act("dynamic", json!({ "name": "p" }));
    s.idle(3);
    let mut got = vec![];
    for kind in ["slurs", "dynamics"] {
        for bar in [0, 1] {
            s.sel(json!({ "op": "marks" }));
            s.select_bars((1, bar), (1, bar));
            filter(&s, kind);
            got.push(boxed(&s));
        }
    }
    let ticks: Vec<f64> = s.marks(json!({})).iter().filter(|m| m["kind"] == "slur" || m["kind"] == "dyn").map(|m| num(&m["tick"])).collect();
    assert_eq!(got, [0, 1, 0, 1], "its slur and dynamic are bar 2's, not the bar before's");
    assert!(ticks.len() == 2 && ticks.iter().all(|&t| t < 3840.0), "drawn where the note is: {ticks:?}");
}
