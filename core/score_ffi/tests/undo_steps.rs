//! The editor's undo (core/score_core/src/undo.rs): an edit's writes made by the core itself kept by its step, nested
//! steps one, and the layout's settings (history.rs: mirrored on the master track, copied back after an undo or
//! redo) undone and redone as random histories had them.
use crate::common;
use common::*;

/// a flute's six bars of quarters
fn six_bars() -> Session {
    let notes: Vec<N> = (0..6).flat_map(|b| (0..4).map(move |q| n(b * 4 * Q + q * Q, b * 4 * Q + (q + 1) * Q, 72 + (q % 3) as i32))).collect();
    let s = Session::new(flute(12.0, &notes));
    s.idle(3);
    s
}
fn undo_op(op: &str, name: &str, flags: i32) -> i32 { unsafe { score_ffi::ScoreCore_Undo(c(op).as_ptr(), c(name).as_ptr(), flags) } }
/// a hairpin as text over bar 2, chosen in the dynamics row
fn text_hairpin(s: &Session, dir: i32) {
    s.sel(json!({ "op": "dyn_span", "staff": 1, "t1": 4 * Q, "t2": 8 * Q, "voice": 1 }));
    s.act("hairpin", json!({ "dir": dir, "text": true }));
    s.idle(2);
}
fn last(s: &Session) -> (String, i32) { (s.h.undo_name().unwrap_or_default(), s.h.undo_flags()) }

#[test]
fn a_text_hairpin_s_step() {
    let _one = alone();
    let s = six_bars();
    text_hairpin(&s, 1);
    let written = s.track_data(0, "pins_text");
    assert!(!written.is_empty(), "its track's data written by the core");
    assert_eq!(last(&s), ("Score Editor: crescendo".into(), 5), "one step, keeping the items and the tracks");
    assert_eq!(undo_op("depth", "", 0), 0, "nothing left open");
    s.keys(&[26]);
    assert_eq!(s.track_data(0, "pins_text"), "", "undone");
    s.keys(&[25]);
    assert_eq!(s.track_data(0, "pins_text"), written, "redone");
}

#[test]
fn rubato_s_step() {
    let _one = alone();
    let s = six_bars();
    let project = |s: &Session| serde_json::from_str::<Value>(&s.h.state()).unwrap()["project"]["ScoreEditor"].clone();
    let before = project(&s);
    s.act("rubato", json!({ "m": 1 }));
    s.idle(2);
    let after = project(&s);
    assert!(after.as_object().unwrap().iter().any(|(k, v)| before.get(k) != Some(v)), "the project's data written: {after}");
    let (name, flags) = last(&s);
    assert!(name == "Score Editor: rubato" && flags & 9 == 9, "one step keeping the project's data and the tempo map: {name} {flags}");
}

#[test]
fn nested_steps_are_one() {
    let _one = alone();
    let s = six_bars();
    let steps = s.undo().len();
    undo_op("begin", "", 0);
    text_hairpin(&s, -1);
    undo_op("end", "Score Editor: outer", 4);
    s.idle(2);
    assert_eq!((s.undo().len(), last(&s)), (steps + 1, ("Score Editor: outer".into(), 5)), "the outer's, keeping the tracks the inner wrote");
}

// ---- the layout's settings in random histories ----

const KEYS: [&str; 17] = ["line_gaps", "breaks", "hide_staves", "hidden_marks", "bar_widths", "bar_numbers", "bar_numbers_dy", "credit_title", "credit_subtitle",
                          "credit_composer", "credit_lyricist", "written", "score_key", "note_spacing", "staff_mm", "default_staff_gap", "default_group_gap"];
const TEXTS: [&str; 13] = ["", "6", "2.5", "0:page", "0:line=7;", "0:{guid-2}:0", "none", "Title: 12;\nSecond line", "1;3:abc", "Fantaisie élégante — 日本", "12:34:56", ";;;",
                           "dynamic|pp|0|{guid-1}:0"];
#[derive(Clone, Copy, Debug)]
enum Op { Set(&'static str, &'static str), Gap(i32), Held(i32), Other(&'static str), Undo, Redo }
fn ops(r: &mut Rng, n: usize) -> Vec<Op> {
    (0..n).map(|_| match r.unit() {
        x if x < 0.45 => Op::Set(r.pick(&KEYS), r.pick(&TEXTS)),
        x if x < 0.55 => Op::Gap(r.pick(&[2, 3, 4, 7])),
        x if x < 0.62 => Op::Held(r.pick(&[2, 4, 6])),
        x if x < 0.67 => Op::Other(r.pick(&TEXTS)),
        x if x < 0.85 => Op::Undo,
        _ => Op::Redo,
    }).collect()
}
fn session() -> Session {
    let p = project(vec![track("Clarinet", vec![item(0.0, 8.0, &line(&[60, 62, 64, 65], 240))]), track("Horn", vec![item(0.0, 8.0, &[n(0, Q, 60)])])]);
    let s = Session::new(p.setting("port_history", "1"));
    s.idle(2);
    s
}
/// a value the project keeps, written where the undo sees it
fn project_set(k: &str, v: &str) -> i32 { unsafe { score_ffi::ScoreCore_UndoProject(c"ScoreEditor".as_ptr(), c(k).as_ptr(), c(v).as_ptr()) } }
fn line_gap(key: &str, spaces: i32) {
    for w in list(&call!(ScoreCore_ProjectWrite, json!({ "op": "line_gap", "key": hex(key), "spaces": spaces }))) { project_set(&str_of(&w["key"]), &str_of(&w["value"])); }
}
fn apply(s: &Session, op: Op) {
    match op {
        Op::Set(k, v) => { project_set(k, v); call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" })); }
        Op::Gap(n) => line_gap("0:line", n),
        Op::Held(n) => {                                       // (a drag: one undo step at its end)
            let (x, y) = s.win(|w| (w.mx, w.my));
            s.press_op(json!({ "op": "press", "facts": { "kind": "none", "moved": true, "cap": 1, "x": x, "y": y } }));
            s.win(|w| w.cap = 1);
            line_gap("0:{guid-1}:0", n - 1);
            s.frame();
            line_gap("0:{guid-1}:0", n);
            s.frame();
            s.press_op(json!({ "op": "end" }));
            s.win(|w| w.cap = 0);
            undo_op("point", "Score Editor: space between staves", 8);
        }
        Op::Other(v) => { project_set("link", v); }                 // (not the layout's: no undo)
        Op::Undo => s.keys(&[26]),
        Op::Redo => s.keys(&[25]),
    }
    s.idle(2);
}
fn settings(s: &Session) -> Vec<String> { KEYS.iter().map(|k| s.data(k)).collect() }

#[test]
fn layout_settings_undone_and_redone_as_the_history_had_them() {
    let _one = alone();
    let mut r = Rng::new(5);
    for run in 0..8 {
        let seq: Vec<Op> = ops(&mut r, 25).into_iter().filter(|o| matches!(o, Op::Set(..) | Op::Undo | Op::Redo | Op::Other(_))).collect();
        let s = session();
        // (the model: each setting that changes a step of the history, undo and redo going along it)
        let (mut hist, mut at, mut mirrored) = (vec![settings(&s)], 0, false);
        for (i, &op) in seq.iter().enumerate() {
            match op {
                Op::Set(k, v) => {
                    let mut now = hist[at].clone();
                    let j = KEYS.iter().position(|x| *x == k).unwrap();
                    if now[j] != v { now[j] = v.into(); hist.truncate(at + 1); hist.push(now); at += 1 }
                }
                Op::Undo => at = at.saturating_sub(1),
                Op::Redo => at = (at + 1).min(hist.len() - 1),
                _ => {}
            }
            apply(&s, op);
            assert_eq!(settings(&s), hist[at], "history {run}, step {i}: {op:?}");
            mirrored |= !s.h.track_get(s.h.master_track().unwrap(), &format!("{EXT}layout_state")).unwrap_or_default().is_empty();
        }
        assert!(mirrored, "history {run}: the core keeps a mirror on the master track");
    }
    // (the whole random histories, drags and line gaps among them: no error)
    for run in 0..4 {
        let s = session();
        for op in ops(&mut Rng::new(20 + run), 25) { apply(&s, op) }
    }
}

fn set_and_seen(s: &Session, k: &str, v: &str) { project_set(k, v); call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" })); s.idle(2); }

#[test]
fn page_setup_and_each_layout_setting_undone_and_redone() {
    let _one = alone();
    let s = session();
    for (k, v) in [("staff_mm", "6"), ("line_gaps", "0:line=7;"), ("breaks", "0:page"), ("hide_staves", "0:{guid-1}:0"), ("bar_widths", "0:1.4"), ("bar_numbers", "none"),
                   ("bar_numbers_dy", "2.5"), ("hidden_marks", "dynamic|pp|0|{guid-0}:0"), ("credit_title", "Title: 12;\nSecond line"), ("default_staff_gap", "2"), ("default_group_gap", "5")] {
        let was = s.data(k);
        set_and_seen(&s, k, v);
        assert_eq!(s.data(k), v, "{k}");
        s.keys(&[26]);
        assert_eq!(s.data(k), was, "{k}: undone");
        s.keys(&[25]);
        assert_eq!(s.data(k), v, "{k}: redone");
    }
}

#[test]
fn a_held_drag_is_one_step() {
    let _one = alone();
    let s = session();
    let n = s.undo().len();
    let (x, y) = s.win(|w| (w.mx, w.my));
    s.press_op(json!({ "op": "press", "facts": { "kind": "none", "moved": true, "cap": 1, "x": x, "y": y } }));
    s.win(|w| w.cap = 1);
    line_gap("0:{guid-1}:0", 2);
    s.frame();
    line_gap("0:{guid-1}:0", 4);
    s.frame();
    assert_eq!(s.undo().len(), n, "no step while it's held");
    s.press_op(json!({ "op": "end" }));
    s.win(|w| w.cap = 0);
    undo_op("point", "Score Editor: space between staves", 8);
    s.idle(2);
    assert!(s.undo().len() == n + 1 && s.data("line_gaps").contains("=4;"), "one step, its last value kept: {}", s.data("line_gaps"));
    s.keys(&[26]);
    assert_eq!(s.data("line_gaps"), "");
    s.keys(&[25]);
    assert!(s.data("line_gaps").contains("=4;"));
}

#[test]
fn a_write_changing_nothing_and_the_redo_branch() {
    let _one = alone();
    let s = session();
    line_gap("0:line", 7);
    s.idle(2);
    let n = s.undo().len();
    line_gap("0:line", 7);
    s.idle(2);
    assert_eq!(s.undo().len(), n, "the same again: no step");
    s.keys(&[26]);
    line_gap("0:line", 3);
    s.idle(2);
    let branch = s.data("line_gaps");
    s.keys(&[25]);
    assert_eq!(s.data("line_gaps"), branch, "an edit after an undo: what was undone can't be redone");
}

#[test]
fn the_first_undo_before_the_mirror_and_opened_again() {
    let _one = alone();
    // (the first step taken before the core kept its mirror on the master track: the layout as it was all the same)
    let s = session();
    let was = s.data("staff_mm");
    set_and_seen(&s, "staff_mm", "6");
    s.keys(&[26]);
    assert_eq!((s.st()["spacing"].clone(), s.data("staff_mm")), (json!(1.0), was));
    s.keys(&[25]);
    assert_eq!(s.data("staff_mm"), "6");
    let (saved, baseline) = (s.h.track_get(s.h.master_track().unwrap(), &format!("{EXT}layout_state")).unwrap_or_default(), s.data("layout_baseline"));
    assert!(!saved.is_empty());
    // (opened again, the project's values not the mirror's: the mirror's taken)
    let p = project(vec![track("Clarinet", vec![item(0.0, 8.0, &line(&[60, 62, 64, 65], 240))]), track("Horn", vec![item(0.0, 8.0, &[n(0, Q, 60)])])])
        .setting("port_history", "1").data("layout_baseline", &baseline).data("note_spacing", "0.3");
    let s = Session::with(p, |_, h| { h.track_set(h.master_track().unwrap(), &format!("{EXT}layout_state"), &saved); });
    s.idle(2);
    assert_eq!((s.st()["spacing"].clone(), s.data("staff_mm")), (json!(1.0), "6".to_string()));
}
