//! The score's right-click menus and T, K and Q's (and the tempo menu T had), opened and done by the core (score_menus.rs): what each offers for
//! what's under the mouse or selected, the item picked done as one step, nothing done when the menu is closed; an item
//! once picked not there to pick again.
use crate::common;
use common::edit::scale;
use common::*;

fn session() -> Session { let s = Session::new(scale()); s.idle(3); s }
/// a menu opened by `open`, an item picked (0: closed): its text, the steps added
fn pick(s: &Session, open: impl FnOnce(), choice: impl Into<Pick>) -> (String, Vec<String>) {
    let n = s.undo().len();
    s.win(|w| { w.last_menu.clear(); w.menu = choice.into() });
    open();
    s.idle(1);
    s.win(|w| w.menu = Pick::None);
    (s.win(|w| w.last_menu.clone()), s.undo()[n..].to_vec())
}
/// the time signatures in the tempo map: "qn:num/den"
fn meters(s: &Session) -> String {
    (0..s.h.tempo_count().unwrap()).filter_map(|i| s.h.tempo_marker(i)).filter(|m| m.num > 0).map(|m| format!("{}:{}/{}", s.h.time_qn(m.time).unwrap(), m.num, m.den)).collect::<Vec<_>>().join(" ")
}
/// the key changes: "bar:fifths", bars 0-based
fn keys(s: &Session) -> String {
    score_core::project::key_changes(s.h).into_iter().map(|(m, k)| format!("{}:{}", m.f(), k.f())).collect::<Vec<_>>().join(" ")
}
fn key(s: &Session, c: char) -> impl FnOnce() + '_ { move || s.keys(&[c as i64]) }
fn right(s: &Session, at: P) -> impl FnOnce() + '_ { move || s.click_with(at, RMB) }
fn barline_1(s: &Session) -> P { s.bar_point_at(1, 1.0, 1, 2.0) }
/// bar 1's barline, on its own line (after a break, where bar 1's end is across is where the next line starts)
fn bar_1_s_end(s: &Session) -> P {
    let p = s.placed();
    let m = &p.lay["measures"][0];
    p.screen(num(&m["x"]) + num(&m["w"]) - 0.05, num(&p.lay["staves"][0]["top"]) + 2.0)
}

#[test]
fn t_a_time_signature() {
    let _one = alone();
    let s = session();
    s.click(s.heads()[4]);                                        // (note 5: bar 2)
    let (text, undo) = pick(&s, key(&s, 't'), 0);
    assert!(text.contains("3/4") && undo.is_empty() && meters(&s).is_empty(), "T on a note, its menu closed: nothing done: {text}");
    let (_, undo) = pick(&s, key(&s, 't'), "3/4");
    assert!(meters(&s).starts_with("4:3/4") && undo.len() == 1, "T, 3/4: at the note's bar (2), one step: {} {undo:?}", meters(&s));
    let s = session();
    s.click(barline_1(&s));
    let on = s.st()["sel_barline"]["m"].clone();
    let (_, undo) = pick(&s, key(&s, 't'), "6/8");
    assert!(on == 0 && meters(&s).starts_with("4:6/8") && undo.len() == 1, "T with bar 1's barline selected: 6/8 at bar 2: {on} {}", meters(&s));
}

#[test]
fn k_a_key_signature() {
    let _one = alone();
    let s = session();
    s.click(s.heads()[4]);                                        // (note 5: bar 2)
    let (text, undo) = pick(&s, key(&s, 'k'), 0);
    assert!(text.contains("G major / E minor") && undo.is_empty() && keys(&s).is_empty(), "K on a note, its menu closed: nothing done: {text}");
    let (_, undo) = pick(&s, key(&s, 'k'), "G major / E minor");
    assert!(keys(&s) == "1:1" && undo.len() == 1, "K, G major: at the note's bar (2), one step: {} {undo:?}", keys(&s));
    let s = session();
    s.click(barline_1(&s));
    let (_, undo) = pick(&s, key(&s, 'k'), "D major / B minor");
    assert!(keys(&s) == "1:2" && undo.len() == 1, "K with bar 1's barline selected: D major at bar 2: {}", keys(&s));
}

#[test]
fn q_a_clef() {
    let _one = alone();
    let s = session();
    let (text, undo) = pick(&s, key(&s, 'q'), 0);
    assert!(text.is_empty() && undo.is_empty() && s.notice().as_deref() == Some("Q (clef): select a note or a bar first."), "nothing selected: no menu, said what to do: {:?}", s.notice());
    s.click(barline_1(&s));
    let (_, undo) = pick(&s, key(&s, 'q'), "Bass");
    assert!(s.clefs(0) == [(4 * Q, "bass".to_string())] && undo.len() == 1, "Q with bar 1's barline selected: a bass clef from bar 2: {:?}", s.clefs(0));
}

#[test]
fn the_tempo_markings() {
    let _one = alone();
    let s = session();
    let tempo = || { s.act("bar_hotkey", json!({ "kind": "tempo" })); };
    let (text, undo) = pick(&s, tempo, 0);
    assert!(text.contains("rit.") && text.contains("accel.") && !text.contains("Fermata") && undo.is_empty(), "nothing selected: the tempo markings, no fermata: {text}");
    s.act("select_staves", json!({}));
    s.idle(1);
    let (text, _) = pick(&s, || { s.act("bar_hotkey", json!({ "kind": "tempo" })); }, 0);
    assert!(text.contains("Fermata"), "every bar and its notes selected: the fermatas too: {text}");
}

#[test]
fn a_barline_s_menu() {
    let _one = alone();
    let s = session();
    let (text, undo) = pick(&s, right(&s, barline_1(&s)), 0);
    assert!(s.st()["sel_barline"]["m"] == 0 && text.contains("Clef change before bar 2") && text.contains("Bar 1 as the score spaces it") && undo.is_empty(), "selected, its menu: {text}");
    let last = list(&s.layout()["measures"]).len();
    s.win(|w| w.last_menu.clear());
    s.act("barline_menu", json!({ "m": last - 1, "staff": 1 }));
    let text = s.win(|w| w.last_menu.clone());
    assert!(text.starts_with(">Repeats|") && text.ends_with(&format!("|<No repeats or signs on bar {last}|Bar {last} as the score spaces it")), "the last one's: its repeats and width only: {text}");
}

#[test]
fn a_line_or_page_break_at_a_selected_barline() {
    let _one = alone();
    let s = session();
    let (text, undo) = pick(&s, right(&s, bar_1_s_end(&s)), "Line break at this barline");
    assert!(text.contains("|Page break at this barline") && undo.len() == 1 && s.data("breaks") == "0:line", "bar 1's barline: a line break after bar 1, one step: {} {text}", s.data("breaks"));
    s.click(barline_1(&s));
    assert!(s.st()["sel_barline"]["m"] != 0, "where the next line starts: not bar 1's barline, which ends the line before: {}", s.st()["sel_barline"]);
    // (now the line's last barline: selected and its menu the same)
    let (text, undo) = pick(&s, right(&s, bar_1_s_end(&s)), "Page break at this barline");
    assert!(s.st()["sel_barline"]["m"] == 0 && text.contains("!Line break at this barline") && undo.len() == 1 && s.data("breaks") == "0:page",
            "at the line's end, checked; a page break in its place: {} {text}", s.data("breaks"));
    let (text, _) = pick(&s, right(&s, bar_1_s_end(&s)), "Page break at this barline");
    assert!(text.contains("!Page break at this barline") && s.data("breaks").is_empty(), "picked again: taken out: {:?}", s.data("breaks"));
}

#[test]
fn a_bar_s_menu_on_the_pages() {
    let _one = alone();
    let s = session();
    let at = || s.bar_point_at(2, 0.93, 1, 5.5);
    let (page, _) = pick(&s, right(&s, at()), 0);
    assert!(page.contains("Bar width") && page.contains("Line break after this bar") && page.contains("Make into system (bar 2)"), "its breaks and formatting: {page}");
    let (_, undo) = pick(&s, right(&s, at()), "Line break after this bar");
    let (text, _) = pick(&s, right(&s, at()), 0);
    assert!(undo.len() == 1 && text.contains("!Line break after this bar"), "a line break picked: one step, checked in the menu then: {undo:?}");
}

#[test]
fn a_staff_s_menu_and_an_item_picked_once() {
    let _one = alone();
    let s = session();
    let (text, _) = pick(&s, right(&s, (s.names_x(), s.bar_point_at(1, 0.5, 1, 2.0).1)), "Clef>Alto");
    assert!(text.contains("Hide this instrument") && s.track_data(0, "clef") == "alto", "a staff's name right-clicked, Clef > Alto: the track's: {text}");
    let refused = |picked: i64| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { s.act("menu_item", json!({ "picked": picked })); })).err()
        .map(|e| e.downcast_ref::<String>().cloned().unwrap_or_default()).unwrap_or_default();
    assert!(refused(1).contains("no such item in the menu"), "an item once picked: not there to pick again");
    s.act("staff_menu", json!({ "staff": 1 }));
    assert!(refused(999).contains("no such item in the menu"), "nor one past the menu's last");
}

#[test]
fn a_barline_clicked_near_it() {
    let _one = alone();
    let q: Vec<N> = (0..64).map(|i| n(i * Q, (i + 1) * Q, 60 + (i % 8) as i32)).collect();
    let lo: Vec<N> = (0..64).map(|i| n(i * Q, (i + 1) * Q, 40 + (i % 8) as i32)).collect();
    for sp in [4.0, 5.0, 6.5] {
        let s = Session::new(project(vec![track("Flute", vec![item(0.0, 32.0, &q)]), track("Piano", vec![item(0.0, 32.0, &[q.clone(), lo.clone()].concat())])])
            .setting("space", &sp.to_string()).size(1100.0, 1400.0));
        s.idle(3);
        // (the barlines drawn, through a staff or more: clicked in their top staff; a double one's thin line left out)
        let drawn: Vec<(P, f64, f64)> = s.ops().into_iter().filter(|o| !o.over && o.is(common::draw::Kind::Rect) && o.y > 94.0 && o.h > 3.9 * sp && o.w < 0.7 * sp + 2.0)
            .map(|o| ((o.x + o.w / 2.0, o.y), o.h, o.w)).collect();
        // (each barline: its last line's middle, its top, its height, and the middle of all its lines, a double one's two)
        let lines: Vec<(P, f64, f64)> = drawn.iter().copied().filter(|&((x, y), ..)| !drawn.iter().any(|&((x2, y2), ..)| y2 == y && x2 > x && x2 - x < sp))
            .map(|((x, y), h, w)| {
                let left = drawn.iter().filter(|&&((x2, y2), ..)| y2 == y && x2 <= x && x - x2 < sp).map(|&((x2, _), _, w2)| x2 - w2 / 2.0).fold(x - w / 2.0, f64::min);
                ((x, y), h, (left + x + w / 2.0) / 2.0)
            }).collect();
        let sel = |at: P| { s.act("deselect", json!({})); s.click(at); s.st()["sel_barline"].clone() };
        let (mut seen, mut across) = (0, 0);
        for ((x, top), h, mid) in lines {
            let y = top + 2.0 * sp;
            let on = sel((x, y));
            if on.is_null() { continue }                          // (a line's first, the last's thin line: no bar ends there)
            let (l, r) = (sel((x - 4.0, y)), sel((x + 4.0, y)));
            assert!(l == on && r == on, "sp {sp}: 4 pixels either side of the barline at {x:.1}, {y:.0}: {on}, left {l}, right {r}");
            // (shown over it as drawn: centred on it, from its top to its bottom, not past them)
            // (what's drawn over the score with it selected and not: the edit cursor the click took there left out)
            sel((x, y));
            let rects = |s: &Session| s.ops().into_iter().filter(|o| o.over && o.is(common::draw::Kind::Rect) && o.h >= h - 1.0 && (o.x + o.w / 2.0 - x).abs() < 3.0 * sp).collect::<Vec<_>>();
            let with = rects(&s);
            s.act("deselect", json!({}));
            let without: Vec<(f64, f64, f64, f64)> = rects(&s).iter().map(|o| (o.x, o.y, o.w, o.h)).collect();
            let over: Vec<_> = with.into_iter().filter(|o| !without.contains(&(o.x, o.y, o.w, o.h))).collect();
            assert!(over.len() == 2 && over.iter().all(|o| (o.x + o.w / 2.0 - mid).abs() <= 1.0 && (o.y - top).abs() <= 1.0 && (o.y + o.h - top - h).abs() <= 1.0),
                    "sp {sp}: the barline at {mid:.1} shown centred on it, all its height ({top:.0} to {:.0}): {:?}", top + h, over.iter().map(|o| (o.x, o.w, o.y, o.h)).collect::<Vec<_>>());
            // (a grand staff's, between its staves: clicked there too)
            if h > 8.0 * sp {
                let mid = top + h / 2.0;
                let (m, l, r) = (sel((x, mid)), sel((x - 4.0, mid)), sel((x + 4.0, mid)));
                assert!(m["m"] == on["m"] && l["m"] == on["m"] && r["m"] == on["m"], "sp {sp}: between the staves, at {x:.1}, {mid:.0}: {m}, left {l}, right {r}");
                across += 1;
            }
            seen += 1;
        }
        assert!(seen >= 30 && across >= 10, "sp {sp}: {seen} barlines clicked, {across} between a grand staff's staves");
    }
}

/// a grand staff's barline selected on a line its staves were moved apart on (the room under the upper one given by
/// hand: drawn a staff at a time): shown once, over both staves and the line joining them, not a piece a staff
#[test]
fn a_barline_shown_whole_across_a_grand_staff_moved_apart() {
    let _one = alone();
    let q: Vec<N> = (0..16).map(|i| n(i * Q, (i + 1) * Q, 72)).chain((0..16).map(|i| n(i * Q, (i + 1) * Q, 43))).collect();
    let s = Session::new(project(vec![track("Piano", vec![item(0.0, 8.0, &q)])]).data("line_gaps", &format!("0:{}:2=4;", guid(0))).setting("page", "1"));
    s.idle(3);
    let sp = s.space();
    // (bar 1's barline as drawn, through both staves: its middle, top and bottom)
    let p = s.placed();
    let m = &p.lay["measures"][0];
    let end = p.screen(num(&m["x"]) + num(&m["w"]) - 0.08, num(&p.lay["staves"][0]["top"]) + 2.0);
    let line = s.ops().into_iter().filter(|o| !o.over && o.is(common::draw::Kind::Rect) && o.h > 8.0 * sp && (o.x + o.w / 2.0 - end.0).abs() < sp)
        .map(|o| (o.x + o.w / 2.0, o.y, o.y + o.h)).next().expect("bar 1's barline, through both staves");
    let rects = |s: &Session| s.ops().into_iter().filter(|o| o.over && o.is(common::draw::Kind::Rect) && (o.x + o.w / 2.0 - line.0).abs() < 2.0 * sp)
        .map(|o| (o.x, o.y, o.w, o.h)).collect::<Vec<_>>();
    s.act("deselect", json!({}));
    let without = rects(&s);
    s.click(end);
    assert_eq!(s.st()["sel_barline"]["m"], 0, "bar 1's barline selected");
    let shown: Vec<_> = rects(&s).into_iter().filter(|r| !without.contains(r)).collect();
    assert!(shown.len() == 2 && shown.iter().all(|&(x, y, w, h)| (y - line.1).abs() <= 1.0 && (y + h - line.2).abs() <= 1.0 && (x + w / 2.0 - line.0).abs() <= 1.0),
            "its box and its line, each once, from its top, not above it, ({:.0}) to its bottom ({:.0}), centred on it ({:.1}): {shown:?}", line.1, line.2, line.0);
}
