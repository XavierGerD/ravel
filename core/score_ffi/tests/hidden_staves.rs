//! Lines on the pages hiding their top staves: the input hint over them; the first staff shown dragged (its own room,
//! not the line's), down and up, after Fit to page too; the room by hand a hidden staff had, taken away when it's shown,
//! and the old kind of it repaired when opened; clicks and rubber bands over them not reaching a hidden staff; a line
//! folded up dragged up by its first shown staff; a slur's pin and a trill line's end found where they're drawn.
use crate::common;
use common::*;
use common::place::hidden;

/// a flute hidden on the first line, an oboe's two quarters
fn hidden_flute() -> Project {
    project(vec![track("Flute", vec![item(0.0, 8.0, &[])]), track("Oboe", vec![item(0.0, 8.0, &[n(0, Q, 72), n(Q, 2 * Q, 74)])])])
        .setting("page", "1").data("hide_staves", &format!("0:{}:0", guid(0)))
}
fn opened(p: Project) -> Session { let s = Session::new(p); s.idle(3); s }
fn edited(s: &Session) { call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited" })); s.idle(3); }
fn systems(s: &Session) -> Vec<Value> { list(&s.pages()["systems"]) }
fn gaps(s: &Session) -> std::collections::BTreeMap<String, f64> {
    s.data("line_gaps").split(';').filter_map(|e| e.split_once('=')).map(|(k, v)| (k.to_string(), v.parse().unwrap())).collect()
}
/// a staff's top on line k (from 1), as it's drawn
fn drawn_top(s: &Session, k: usize, staff: usize) -> f64 { let p = s.placed(); num(&p.lay["staves"][staff - 1]["top"]) - p.staff_dy(&systems(s)[k - 1], staff).unwrap() }
/// staff i on line k pressed by its empty middle (past its first note), its bar selected, and dragged down by so many
/// pixels
fn drag_staff(s: &Session, k: usize, staff: usize, by: f64) {
    s.keys(&[ESC]);
    let (p, sy) = (s.placed(), systems(s)[k - 1].clone());
    let x = s.find(json!({ "staff": staff })).iter().map(|h| num(&h["x2"])).filter(|&x| x >= num(&sy["xa"]) && x < num(&sy["xb"])).fold(f64::MAX, f64::min);
    let r = p.system_rect(&sy);
    let at = (r.4 + (x + 2.0) * p.sp, r.5 + (num(&p.lay["staves"][staff - 1]["top"]) + 2.0 - p.staff_dy(&sy, staff).unwrap()) * p.sp);
    s.click(at);

    s.drag(at, (at.0, at.1 + by));
    s.idle(3);
}
/// staff si taken hold of on the line with bar (0-based), as a press on its band does, and dragged down by so many pixels
fn hold_staff(s: &Session, si: usize, bar: i64, by: f64) {
    let st = s.st();
    s.press_op(json!({ "op": "press", "facts": { "x": 100, "y": 100, "sx": st["scroll_x"], "sy": st["scroll_y"], "moved": false, "kind": "band", "cap": 1, "gap": [si, bar] } }));
    for cap in [LMB, LMB, 0] { s.mouse((100.0, 100.0 + by), cap) }
    s.idle(3);
}
/// the room between line k (from 2) and the one before it
fn line_gap(s: &Session, k: usize) -> f64 {
    let (sys, h) = (systems(s), num(&s.layout()["height"]));
    num(&sys[k - 1]["y"]) - (num(&sys[k - 2]["y"]) + sys[k - 2]["h"].as_f64().unwrap_or(h))
}

#[test]
fn the_input_hint_over_a_line_folded_up() {
    let _one = alone();
    let s = opened(hidden_flute());
    let (p, sy) = (s.placed(), systems(&s)[0].clone());
    assert!(hidden(&sy) == [1], "{sy}");
    let top = |i: usize| num(&p.lay["staves"][i]["top"]);
    assert!((top(1) - p.staff_dy(&sy, 2).unwrap() - top(0)).abs() < 0.01, "the oboe's staff where the line's first is");
    let r = p.system_rect(&sy);
    let at = (r.4 + (num(&p.lay["measures"][0]["first_x"]) + 1.25) * p.sp, r.5 + (top(1) + 2.0 - p.staff_dy(&sy, 2).unwrap()) * p.sp);
    s.mouse(at, 0);
    s.typed("n");
    s.mouse(at, 0);
    s.idle(2);
    let overlay = s.win(|w| w.overlay.clone());
    let own = overlay.rsplit("W\n").next().unwrap_or("");
    assert!(overlay.contains("W\n") && own.contains(&format!(" {}\n", hex("B4"))), "the hint in the window's own layer, clipped to no line: {}", &overlay[overlay.len().saturating_sub(800)..]);
}

#[test]
fn the_first_staff_shown_dragged_down() {
    let _one = alone();
    let s = opened(hidden_flute());
    let base = num(&s.layout()["staves"][0]["top"]);
    drag_staff(&s, 1, 2, 20.0);
    let g = gaps(&s);
    assert!(g.get("0:line").map_or(true, |v| *v <= 0.0), "not the line's room: {g:?}");
    assert!(g.get(&format!("0:{}:0", guid(1))).is_some_and(|v| *v > 0.0), "the oboe's own: {g:?}");
    assert!(drawn_top(&s, 1, 2) > base + 0.5, "it came down");
}

/// a piccolo, an oboe's quarter a bar, eight bars on four lines
fn four_lines() -> Project {
    project(vec![track("Piccolo", vec![item(0.0, 32.0, &[])]), track("Oboe", vec![item(0.0, 32.0, &(0..8).map(|b| n(b * 4 * Q, b * 4 * Q + Q, 72)).collect::<Vec<_>>())])])
        .setting("page", "1").data("breaks", "1:line 3:line 5:line")
}
fn hide_top_on_line_2(s: &Session) {
    let sy = systems(s)[1].clone();
    s.act("hide_staves", json!({ "m1": num(&sy["m1"]) - 1.0, "m2": num(&sy["m2"]) - 1.0, "staff": 1 }));
    s.idle(3);
    assert!(hidden(&systems(s)[1]) == [1], "the piccolo hidden on line 2");
}

#[test]
fn hidden_after_fit_to_page() {
    let _one = alone();
    let s = opened(four_lines());
    s.press("fit_page");
    s.idle(3);
    let before = line_gap(&s, 2);
    assert!(before > 4.0, "{before}");
    hide_top_on_line_2(&s);
    let after = line_gap(&s, 2);
    assert!(after < 2.0 && after < before - 2.0, "the room fitted for the staff hidden, gone with it: {before} {after}");
}

#[test]
fn a_line_hiding_its_top_dragged_by_its_first_shown_staff() {
    let _one = alone();
    let s = opened(four_lines());
    hide_top_on_line_2(&s);
    let m = (num(&systems(&s)[1]["m1"]) - 1.0) as i64;
    drag_staff(&s, 2, 2, 80.0);
    let g = gaps(&s);
    assert!(g.get(&format!("{m}:line")).map_or(true, |v| *v <= 0.0) && g.get(&format!("{m}:{}:0", guid(1))).is_some_and(|v| *v > 0.0), "down: the staff's own room, not the page's: {g:?}");
    // (after Fit to page: dragged up, the room it fitted made less, the staff's own none)
    let s = opened(four_lines());
    hide_top_on_line_2(&s);
    s.press("fit_page");
    s.idle(3);
    let line = format!("{m}:line");
    let before = gaps(&s).get(&line).copied().unwrap_or(0.0);
    drag_staff(&s, 2, 2, -80.0);
    let g = gaps(&s);
    assert!(before > 0.0 && g.get(&line).copied().unwrap_or(0.0) < before - 0.5, "up: the line's room fitted made less: {before} {g:?}");
    assert!(g.get(&format!("{m}:{}:0", guid(1))).copied().unwrap_or(0.0).abs() < 1e-4, "{g:?}");
}

#[test]
fn the_old_room_over_a_line_hiding_its_top_repaired_when_opened() {
    let _one = alone();
    let s = opened(four_lines().data("hide_staves", &format!("0:{0}:0 1:{0}:0", guid(0))).data("line_gaps", "2:line=14;"));
    assert!(!gaps(&s).contains_key("2:line") && s.data("hidden_line_offsets_repaired") == "4", "{:?} {:?}", gaps(&s), s.data("hidden_line_offsets_repaired"));
}

#[test]
fn shown_again_its_room_taken_away() {
    let _one = alone();
    // (189: the oboe's room made less while the flute over it was hidden; the clarinet's more, and the last line's, kept)
    let p = project(vec![track("Flute", vec![item(0.0, 16.0, &[])]), track("Oboe", vec![item(0.0, 16.0, &[n(0, Q, 72)])]), track("Clarinet", vec![item(0.0, 16.0, &[])])])
        .setting("page", "1").data("hide_staves", &format!("0:{}:0", guid(0))).data("line_gaps", &format!("0:{}:0=-5;0:{}:0=3;999:line=-1;", guid(1), guid(2)));
    let s = opened(p);
    assert!(hidden(&systems(&s)[0]) == [1]);
    let n = s.undo().len();
    s.act("show_staff", json!({ "line": 1, "first": 1, "last": 1 }));
    s.idle(3);
    let g = gaps(&s);
    assert!(!g.contains_key(&format!("0:{}:0", guid(1))) && g[&format!("0:{}:0", guid(2))] == 3.0 && g["999:line"] == -1.0, "{g:?}");
    assert!(hidden(&systems(&s)[0]).is_empty() && s.undo().len() == n + 1);
}

#[test]
fn a_click_over_the_line_not_on_the_hidden_staff() {
    let _one = alone();
    let s = opened(hidden_flute());
    let (p, sy) = (s.placed(), systems(&s)[0].clone());
    let r = p.system_rect(&sy);
    let flute = format!("{:x}:0", s.track(0).0 as usize);
    for dy in -1..=5 {
        s.click((r.4 + (num(&p.lay["measures"][0]["first_x"]) + 2.5) * p.sp, r.5 + (num(&p.lay["staves"][0]["top"]) + dy as f64) * p.sp));
        assert_ne!(str_of(&s.st()["sel_bars"]["a"]["key"]), flute, "{dy} spaces under the line's top: not the flute's bar");
    }
}

#[test]
fn rubber_bands_over_a_line_hiding_its_top() {
    let _one = alone();
    let s = opened(hidden_flute());
    let (p, sy) = (s.placed(), systems(&s)[0].clone());
    let r = p.system_rect(&sy);
    let h = s.find(json!({ "staff": 2 }))[0].clone();
    let (x, y) = (r.4 + (num(&h["x1"]) + num(&h["x2"])) / 2.0 * p.sp, r.5 + ((num(&h["y1"]) + num(&h["y2"])) / 2.0 - p.staff_dy(&sy, 2).unwrap()) * p.sp);
    s.drag((x - 1.2 * p.sp, y - p.sp), (x + 1.2 * p.sp, y + p.sp));
    assert_eq!(s.selected(1), [0], "the note in it");
    s.keys(&[ESC]);
    s.drag((r.4 + num(&sy["xa"]) * p.sp + 2.0, r.1 + 1.0), (r.4 + num(&sy["xb"]) * p.sp - 2.0, r.1 + r.3 - 1.0));
    assert_eq!(s.selected(1), [0, Q], "the line's notes");
}

#[test]
fn a_rubber_band_around_one_note_on_the_pages() {
    let _one = alone();
    let s = opened(flute(96.0, &(0..96).map(|i| n(i * Q, (i + 1) * Q, 60 + ((i + 1) * 5 % 12) as i32)).collect::<Vec<_>>()).setting("page", "1"));
    let h = s.find(json!({ "ids": true }))[5].clone();
    let at = s.hit_center(&h);
    let sp = s.space();
    s.drag((at.0 - 1.2 * sp, at.1 - sp), (at.0 + 1.2 * sp, at.1 + sp));
    assert_eq!(s.selected(0), [num(&h["ev"]["tick"]) as i64], "just that note");
}

#[test]
fn a_line_folded_up_dragged_up() {
    let _one = alone();
    // (four staves, the top two hidden on the second line: the next line's bar number drawn far up with them, clipped,
    // not the line's ink; dragged up by its first shown staff, the line comes up)
    let tracks = (1..=4).map(|i: i64| track(&format!("Staff {i}"), vec![item(0.0, 48.0, &(0..12).filter(|&b| i >= 3 || !(4..8).contains(&b)).map(|b| n(b * 4 * Q, b * 4 * Q + Q, 60 + i as i32 * 3)).collect::<Vec<_>>())])).collect();
    let s = opened(project(tracks).setting("page", "1").data("breaks", "3:line 7:line").data("hide_staves", &format!("4:{}:0 4:{}:0", guid(0), guid(1))).data("bar_numbers", "system").size(1200.0, 1600.0));
    let sys = systems(&s);
    assert!(hidden(&sys[1]) == [1, 2] && hidden(&sys[2]).is_empty() && num(&sys[2]["page"]) == 1.0);
    let sp = s.space();
    let y2 = num(&sys[1]["y"]);
    hold_staff(&s, 3, 4, -0.5 * sp);
    assert!((gaps(&s)["4:line"] + 0.5).abs() < 1e-6 && num(&systems(&s)[1]["y"]) < y2, "half a space up: {:?}", gaps(&s));
    // (closer already than its ink would have it, as Fit to page may leave it: dragged up, it stays; on a line showing
    // its first staff too; down, it moves. The least room: as far up as a drag takes it)
    let set = |k: &str, v: f64| { s.h.project_set_bytes("ScoreEditor", "line_gaps", format!("{k}={v};").as_bytes()); edited(&s) };
    for (k, bar, staff) in [("4:line", 4, 3), ("8:line", 8, 1)] {
        set(k, 0.0);
        hold_staff(&s, staff, bar, -30.0 * sp);
        let least = gaps(&s)[k];
        assert!(staff == 1 || least < -1.0, "{k}: room to come up, the notes far apart: {least}");
        set(k, least - 3.0);
        hold_staff(&s, staff, bar, -0.5 * sp);
        assert!((gaps(&s)[k] - least + 3.0).abs() < 1e-4, "{k}: up, it stays: {least} {:?}", gaps(&s));
        if staff == 1 {
            hold_staff(&s, staff, bar, 0.5 * sp);
            assert!((gaps(&s)[k] - least + 2.5).abs() < 1e-4, "{k}: down, it moves: {least} {:?}", gaps(&s));
        }
    }
}

#[test]
fn a_slur_and_a_trill_line_on_the_first_shown_staff() {
    let _one = alone();
    let p = project(vec![track("Flute", vec![item(0.0, 8.0, &[])]), track("Oboe", vec![item(0.0, 8.0, &[n(0, Q, 79), n(Q, 2 * Q, 81)]).ccs(&[cc(0, 19, 1), cc(1919, 19, 0)]).data("ornament", "0:tl:2:0:1920")])])
        .setting("page", "1").data("hide_staves", &format!("0:{}:0", guid(0)));
    let s = opened(p);
    let (pl, sy) = (s.placed(), systems(&s)[0].clone());
    let (r, dy) = (pl.system_rect(&sy), pl.staff_dy(&sy, 2).unwrap());
    let m = s.marks_of("slur").pop().expect("a slur");
    let pts: Vec<f64> = list(&m["curve"]["pts"]).iter().map(num).collect();
    assert!(m["staff"] == 2 && m["curve"]["fold"].is_null() && pts[1] < num(&pl.lay["staves"][1]["top"]), "over the oboe's staff: {m}");
    let b = |a: f64, b: f64, c: f64, d: f64| 0.125 * a + 0.375 * b + 0.375 * c + 0.125 * d;
    s.click((r.4 + b(pts[0], pts[2], pts[4], pts[6]) * pl.sp, r.5 + (b(pts[1], pts[3], pts[5], pts[7]) - dy) * pl.sp));
    assert_eq!(s.picked(), "slur", "picked where it's drawn");
    let pin = (r.4 + pts[0] * pl.sp, r.5 + (pts[1] - dy) * pl.sp);
    s.drag(pin, (pin.0, pin.1 - 30.0));
    let shape: Vec<f64> = s.track_data(1, "slurs").strip_prefix("0:").unwrap_or("").split(',').filter_map(|v| v.parse().ok()).collect();
    assert!(shape.len() == 8 && shape[1] < -1.0 && shape[3] < -1.0 && shape[5] == 0.0 && shape[7] == 0.0, "its start pin dragged, with its handle: {shape:?}");
    let m = s.marks(json!({})).into_iter().filter(|m| m["name"] == "tl").last().expect("a trill line");
    assert!(m["staff"] == 2 && !m["hx"].is_null());
    s.keys(&[ESC]);
    s.click((r.4 + (num(&m["hx"]) - 0.8) * pl.sp, r.5 + ((num(&m["y1"]) + num(&m["y2"])) / 2.0 - dy) * pl.sp));
    assert_eq!(s.st()["sel_mark"], m["i"], "the trill line picked where it's drawn");
    let end = (r.4 + num(&m["hx"]) * pl.sp, r.5 + (num(&m["hy"]) - dy) * pl.sp);
    let was = s.clip_data(1, 0, "ornament");
    s.drag(end, (end.0 - 3.0 * pl.sp, end.1));
    assert!(s.clip_data(1, 0, "ornament") != was && s.last_undo().contains("trill"), "its end handle found where it's drawn: {was} {} {:?}", s.clip_data(1, 0, "ornament"), s.undo());
}
