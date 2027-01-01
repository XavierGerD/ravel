//! Make into system / Make into page (page mode): the selected bars forced onto one line, or one page, of their own,
//! from a bar's right-click menu (and Layout); chosen again, let go; undone; copied bars carrying their holds.
use crate::common;
use common::*;

/// 30 bars (more: 60, on a wider window, the staves 2.5 spaces further apart): a quarter note at the head of each on
/// the flute; the oboe rests after bar 1
fn bars(count: i64) -> Project {
    let fl: Vec<N> = (0..count).map(|b| n(b * 4 * Q, b * 4 * Q + Q, 72)).collect();
    let p = project(vec![track("Flute", vec![item(0.0, 2.0 * count as f64, &fl)]), track("Oboe", vec![item(0.0, 2.0 * count as f64, &[n(0, 2 * Q, 67)])])])
        .setting("space", "5").setting("page", "1");
    if count > 30 { p.setting("default_staff_gap", "2.5").size(2000.0, 1000.0) } else { p.size(1400.0, 1000.0) }
}
fn session(p: Project) -> Session { let s = Session::new(p); s.idle(4); s }
fn breaks(s: &Session) -> String { s.data("breaks") }
fn sorted_words(t: &str) -> String { let mut v: Vec<&str> = t.split_whitespace().collect(); v.sort(); v.join(" ") }
/// the page's lines: (first bar, last bar, page, width laid out, room), bars from 1
fn systems(s: &Session) -> Vec<(i64, i64, i64, f64, f64)> {
    list(&s.pages()["systems"]).iter().map(|sy| (num(&sy["m1"]) as i64, num(&sy["m2"]) as i64, num(&sy["page"]) as i64, num(&sy["xb"]) - num(&sy["xa"]), num(&sy["room"]))).collect()
}
fn heads3(l: &[(i64, i64, i64, f64, f64)]) -> Vec<(i64, i64, i64)> { l.iter().map(|x| (x.0, x.1, x.2)).collect() }
/// bar m's (from 0) point on staff si, 0.8 of the way across it, 3.5 spaces under its top line (clear of the oboe's rests)
fn point(s: &Session, m: usize, si: usize) -> P { s.bar_point_at(m + 1, 0.8, si, 3.5) }
/// the bars selected, from 0
fn selected(s: &Session) -> (i64, i64) {
    s.front();
    let r = call!(ScoreCore_EditorBars, json!({ "id": s.id, "op": "range" }))["range"].clone();
    (num(&r["m1"]) as i64, num(&r["m2"]) as i64)
}
/// an item of a menu: (its number, label, ticked, greyed)
fn menu_item(menu: &str, starts: &str) -> Option<(usize, String, bool, bool)> {
    menu_items(menu).into_iter().enumerate().find(|(_, (p, _))| p.rsplit('>').next().unwrap().starts_with(starts)).map(|(i, (p, f))| (i + 1, p.rsplit('>').next().unwrap().to_string(), f.contains('!'), f.contains('#')))
}
fn rclick(s: &Session, at: P, pick: usize) -> String { s.menu(at, Pick::At(pick)); s.idle(1); s.win(|w| w.last_menu.clone()) }
fn layout_menu(s: &Session, pick: usize) -> String { s.tab_menu("layout", Pick::At(pick)); s.idle(1); s.win(|w| w.last_menu.clone()) }
fn last_undo(s: &Session) -> String { s.undo().last().cloned().unwrap_or_default() }
fn shift_click(s: &Session, at: P) { s.click_with(at, LMB | SHIFT) }

#[test]
fn make_into_system() {
    let _one = alone();
    let s = session(bars(30));
    let plain = systems(&s);
    assert!(plain.len() >= 4 && plain[0].1 < 16, "{plain:?}");
    // (bars 3-16 selected on the oboe, a click and a Shift+click: more than a line holds)
    s.click(point(&s, 2, 2));
    shift_click(&s, point(&s, 15, 2));
    assert_eq!(selected(&s), (2, 15));
    let menu = rclick(&s, point(&s, 4, 2), 0);
    let it = menu_item(&menu, "Make into system").unwrap_or_else(|| panic!("{menu}"));
    assert!(it.1 == "Make into system (bars 3-16)" && !it.2 && !it.3, "the menu on a selected bar: Make into system for the selection, unticked: {it:?}");
    rclick(&s, point(&s, 4, 2), it.0);
    let want = sorted_words(&format!("1:line {} 15:line", (2..15).map(|b| format!("{b}:keep")).collect::<Vec<_>>().join(" ")));
    assert_eq!((breaks(&s), last_undo(&s)), (want.clone(), "make into system".into()), "...chosen: its bars kept together, one undo step");
    let made = systems(&s);
    let line = made.iter().find(|l| l.0 == 3).unwrap_or_else(|| panic!("{made:?}"));
    assert!(line.1 == 16 && (line.3 - line.4).abs() < 0.01, "one line of their own, made narrower to fit it: {line:?}");
    assert!((made[0].0, made[0].1) == (1, 2) && made.iter().any(|l| l.0 == 17), "{made:?}");
    // (made narrower: each bar's note and rests, beats 1 to 3, still in order, inside their bar)
    let lay = s.layout();
    let out: Vec<usize> = (3..=16usize).filter(|&mi| {
        let m = &lay["measures"][mi - 1];
        let (x0, w) = (num(&m["x"]), num(&m["w"]));
        let xs: Vec<f64> = (0..3).map(|beat| score_ffi::ScoreCore_XAt((((mi - 1) * 4 + beat) * 960) as f64)).collect();
        xs.windows(2).any(|p| p[1] <= p[0] + 0.5) || xs.iter().any(|x| *x < x0 || *x > x0 + w)
    }).collect();
    assert!(out.is_empty(), "notes out of their bars or out of order: {out:?}");

    let menu = rclick(&s, point(&s, 4, 2), 0);
    let it = menu_item(&menu, "Make into system").unwrap();
    assert!(it.2, "the menu again: ticked");
    rclick(&s, point(&s, 4, 2), it.0);
    assert_eq!((breaks(&s), last_undo(&s)), (String::new(), "unlock system".into()), "chosen again: let go, its own undo step");
    assert_eq!(heads3(&systems(&s)), heads3(&plain), "...the lines as before");
    s.keys(&[26]);
    assert!(breaks(&s) == want && systems(&s).iter().any(|l| (l.0, l.1) == (3, 16)), "Ctrl+Z: the system back");
}

#[test]
fn make_into_system_from_layout() {
    let _one = alone();
    // (a page break before the bars kept, a line break among them gone)
    let s = session(bars(30).data("breaks", "1:page 4:line"));
    s.click(point(&s, 2, 2));
    shift_click(&s, point(&s, 7, 2));
    let it = menu_item(&layout_menu(&s, 0), "Make into system").unwrap();
    assert!(it.1 == "Make into system (bars 3-8)" && !it.3, "{it:?}");
    layout_menu(&s, it.0);
    assert_eq!(breaks(&s), "1:page 2:keep 3:keep 4:keep 5:keep 6:keep 7:line", "Layout > Make into system: the page break before kept, the line break among them gone");
    let got = systems(&s);
    let line = got.iter().find(|l| l.0 == 3).unwrap();
    assert!(line.1 == 8 && line.2 == 2 && line.2 > got[0].2, "...the line at the top of page 2: {got:?}");
    drop(s);

    // (no selection: the bar right-clicked on a line of its own; Layout's item greyed)
    let s = session(bars(30));
    let it = menu_item(&rclick(&s, point(&s, 5, 2), 0), "Make into system").unwrap();
    assert_eq!(it.1, "Make into system (bar 6)");
    rclick(&s, point(&s, 5, 2), it.0);
    assert!(breaks(&s) == "4:line 5:line" && systems(&s).iter().any(|l| (l.0, l.1) == (6, 6)), "no selection: the bar clicked on a line of its own: {}", breaks(&s));
    assert!(menu_item(&layout_menu(&s, 0), "Make into system").unwrap().3, "...Layout's item greyed");
    drop(s);

    // (the first bars: no break before bar 1)
    let s = session(bars(30));
    s.click(point(&s, 0, 2));
    shift_click(&s, point(&s, 3, 2));
    let it = menu_item(&rclick(&s, point(&s, 1, 2), 0), "Make into system").unwrap();
    rclick(&s, point(&s, 1, 2), it.0);
    assert_eq!(breaks(&s), "0:keep 1:keep 2:keep 3:line", "no break before bar 1");
}

/// a page's height for its lines and a line's height (spaces)
fn page_room(s: &Session) -> (f64, f64) { ((297.0 - 2.0 * 12.0) / (num(&s.st()["staff_mm"]) / 4.0), num(&s.layout()["height"])) }
/// the lines on a page: (y, height) each, in spaces
fn lines_on(s: &Session, page: i64) -> Vec<(f64, f64)> {
    let h = num(&s.layout()["height"]);
    list(&s.pages()["systems"]).iter().filter(|sy| num(&sy["page"]) as i64 == page).map(|sy| (num(&sy["y"]), sy["h"].as_f64().unwrap_or(h))).collect()
}
/// no line over the one before
fn apart(l: &[(f64, f64)]) -> bool { l.windows(2).all(|p| p[1].0 >= p[0].0 + p[0].1 - 1e-6) }
fn holds(s: &Session) -> Vec<i64> { let mut v: Vec<i64> = breaks(&s).split_whitespace().filter(|t| t.ends_with(":hold")).map(|t| t.split(':').next().unwrap().parse().unwrap()).collect(); v.sort(); v }

#[test]
fn make_into_page() {
    let _one = alone();
    // (60 bars: two pages and a bit, six lines a page; stems of 3.5 spaces, or the page made of bars 5-48 isn't too full)
    let s = session(bars(60).setting("stem_len", "3.5"));
    let plain = systems(&s);
    assert!(plain.iter().map(|l| l.2).max() == Some(2) && plain[0].2 == 1, "{plain:?}");
    s.click(point(&s, 4, 2));
    shift_click(&s, point(&s, 47, 2));
    assert_eq!(selected(&s), (4, 47));
    let menu = rclick(&s, point(&s, 10, 2), 0);
    let it = menu_item(&menu, "Make into page").unwrap();
    assert!(it.1 == "Make into page (bars 5-48)" && !it.2 && !it.3, "{it:?}");
    assert_eq!(Some(it.0 - 1), menu_item(&menu, "Make into system").map(|i| i.0), "...after Make into system");
    rclick(&s, point(&s, 10, 2), it.0);
    let br = breaks(&s);
    let words: Vec<&str> = br.split_whitespace().collect();
    assert!(holds(&s) == (4..47).collect::<Vec<_>>() && words.contains(&"3:page") && words.contains(&"47:page") && words.len() == 45, "{br}");
    assert_eq!(last_undo(&s), "make into page");
    let made = systems(&s);
    let (page_h, line_h) = page_room(&s);
    let on: Vec<_> = made.iter().filter(|l| (5..=48).contains(&l.0)).collect();
    assert!(on[0].0 == 5 && on.last().unwrap().1 == 48 && on.iter().all(|l| l.2 == on[0].2), "{made:?}");
    assert!(made.iter().filter(|l| l.1 < 5).all(|l| l.2 < on[0].2) && made.iter().filter(|l| l.0 > 48).all(|l| l.2 > on[0].2), "{made:?}");
    let lines = lines_on(&s, on[0].2);
    let natural = on.len() as f64 * line_h + (on.len() - 1) as f64 * 1.5;
    assert!(natural > page_h && lines.last().unwrap().0 + lines.last().unwrap().1 <= page_h + 1e-6 && lines[0].0 == 0.0 && apart(&lines),
            "bars 5-48 made into a page: one page of their own, closer together to fit it, none over another: {lines:?} {page_h} {line_h}");

    let it = menu_item(&rclick(&s, point(&s, 10, 2), 0), "Make into page").unwrap();
    assert!(it.2, "the menu again: ticked");
    rclick(&s, point(&s, 10, 2), it.0);
    assert_eq!((breaks(&s), last_undo(&s)), (String::new(), "unlock page".into()));
    assert_eq!(heads3(&systems(&s)), heads3(&plain), "chosen again: the pages as before");
    s.keys(&[26]);
    assert_eq!(holds(&s), (4..47).collect::<Vec<_>>(), "Ctrl+Z: the page back");
    drop(s);

    // (a line break among the bars kept, a page break among them gone; a line made into a system inside it still kept)
    let s = session(bars(60).data("breaks", "9:line 20:page"));
    s.click(point(&s, 4, 2));
    shift_click(&s, point(&s, 30, 2));
    let it = menu_item(&layout_menu(&s, 0), "Make into page").unwrap();
    assert!(it.1 == "Make into page (bars 5-31)" && !it.3, "{it:?}");
    layout_menu(&s, it.0);
    let br = breaks(&s);
    let words: Vec<&str> = br.split_whitespace().collect();
    assert!(words.contains(&"9:line") && !words.contains(&"20:page") && words.contains(&"3:page") && words.contains(&"30:page") && holds(&s) == (4..30).collect::<Vec<_>>(), "{br}");
    let got = systems(&s);
    assert!(got.iter().any(|l| l.0 == 11) && got.iter().filter(|l| (5..=31).contains(&l.0)).all(|l| l.2 == got.iter().find(|l| l.0 == 5).unwrap().2), "{got:?}");
    s.act("make_system", json!({ "m1": 11, "m2": 15 }));
    s.idle(1);
    assert!(breaks(&s).split_whitespace().any(|w| w == "11:keep") && holds(&s) == (4..30).collect::<Vec<_>>() && systems(&s).iter().any(|l| (l.0, l.1) == (12, 16)),
            "Make into system inside it keeps the page: {}", breaks(&s));
}

#[test]
fn far_too_many_lines_for_a_page() {
    let _one = alone();
    // (four staves a line, every bar made into one page: the room between the lines gone, then each line's staves
    // closer, a space apart at the least, instead of the lines over each other)
    let part = |p: i32| -> Vec<N> { (0..30).map(|b| n(b * 4 * Q, b * 4 * Q + Q, p)).collect() };
    let s = session(project(["Flute", "Oboe", "Clarinet", "Bassoon"].iter().zip([76, 69, 62, 48]).map(|(name, p)| track(name, vec![item(0.0, 60.0, &part(p))])).collect())
        .setting("space", "5").setting("page", "1").setting("stem_len", "3.5").size(2000.0, 1000.0));   // (stems of 3.5 spaces: the lines too tall for the page)
    let plain = systems(&s);
    s.act("make_page", json!({ "m1": 0, "m2": 29 }));
    s.idle(1);
    let got = systems(&s);
    let (page_h, line_h) = page_room(&s);
    let lines = lines_on(&s, 1);
    assert!(plain.iter().map(|l| l.2).max().unwrap() >= 2 && got.iter().all(|l| l.2 == 1), "{plain:?} {got:?}");
    assert!(lines.len() as f64 * (line_h + 1.5) - 1.5 > page_h, "too many lines for the page: {} {line_h} {page_h}", lines.len());
    assert!(apart(&lines) && lines.last().unwrap().0 + lines.last().unwrap().1 <= page_h + 1e-6 && lines.iter().all(|l| l.1 < line_h), "{lines:?} {page_h} {line_h}");
    // (each line's staves as drawn, folded up by its bands: in order, a space apart at the least)
    let p = s.placed();
    let tops: Vec<f64> = list(&p.lay["staves"]).iter().map(|t| num(&t["top"])).collect();
    let gaps: Vec<f64> = p.systems().iter().flat_map(|sy| (1..tops.len()).map(|i| (tops[i] - p.staff_dy(sy, i + 1).unwrap_or(0.0)) - (tops[i - 1] - p.staff_dy(sy, i).unwrap_or(0.0) + 4.0)).collect::<Vec<_>>()).collect();
    assert!(gaps.iter().all(|g| *g >= 1.0 - 1e-6), "the lines' staves closer, a space apart at the least: {gaps:?}");
}

#[test]
fn copied_bars_carry_their_holds() {
    let _one = alone();
    let s = session(bars(60).data("breaks", "3:page 4:hold 5:hold 6:hold 7:page"));
    s.select_bars((1, 4), (1, 4));
    s.front();
    call!(ScoreCore_EditorBars, json!({ "id": s.id, "op": "bars", "m1": 4, "m2": 7 }));
    s.act("copy", json!({}));
    call!(ScoreCore_EditorBars, json!({ "id": s.id, "op": "bars", "m1": 20, "m2": 23 }));
    s.act("paste", json!({}));
    s.idle(1);
    assert!(holds(&s) == [4, 5, 6, 20, 21, 22] && breaks(&s).split_whitespace().any(|w| w == "23:page"), "copied bars carry their page holds with their breaks: {}", breaks(&s));
}
