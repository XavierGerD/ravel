//! Clear formatting (page mode): the selected bars' layout by hand let go (the ribbon's button, Layout, a selected bar's
//! menu): the breaks after them (line, page, Make into system's bars kept on a line, Make into page's kept on a page),
//! the room by hand on the lines holding them (Fit to page, Even layout, drags), their widths by hand and the room by
//! hand before their notes (a note dragged sideways); the rest of the score's kept.
use crate::common;
use common::*;
use std::collections::BTreeSet;

/// 30 bars: a quarter note at the head of each on the flute; the oboe rests after bar 1
fn bars() -> Project {
    let fl: Vec<N> = (0..30).map(|b| n(b * 4 * Q, b * 4 * Q + Q, 72)).collect();
    project(vec![track("Flute", vec![item(0.0, 60.0, &fl)]), track("Oboe", vec![item(0.0, 60.0, &[n(0, 2 * Q, 67)])])])
        .setting("space", "5").setting("page", "1").size(1400.0, 1000.0)
}
// (by hand: line breaks after bars 4, 8 and 23 (from 1), bars 10-12 kept on a line, a page break after bar 14 and bar
// 15 kept on its page with bar 16; room over the lines starting at bars 5, 9 and 24, and over the oboe on bar 5's
// line; bars 6, 8 and 26 wider)
const BREAKS: &str = "3:line 7:line 9:keep 10:keep 11:line 13:page 14:hold 22:line";
const WIDTHS: &str = "20:1.3;28:1.5;100:1.4";
// (and room before the notes of bars 6, 14 and 26)
const SPACES: &str = "20:1;52:0.5;100:2";
fn gaps() -> String { format!("4:line=3;4:{}:0=2;8:line=1.5;23:line=2.5;", guid(1)) }
fn set_by_hand(breaks: &str, gaps: &str, widths: &str, spaces: &str) -> Project {
    bars().data("breaks", breaks).data("line_gaps", gaps).data("bar_widths", widths).data("note_space", spaces)
}
fn session(p: Project) -> Session { let s = Session::new(p); s.idle(4); s }
fn words(t: &str, sep: char) -> BTreeSet<String> { t.split(sep).filter(|p| !p.trim().is_empty()).map(|p| p.trim().to_string()).collect() }
fn breaks(s: &Session) -> BTreeSet<String> { words(&s.data("breaks"), ' ') }
/// the lines: (first bar, last bar, page, y), bars from 1
fn lines(s: &Session) -> Vec<(i64, i64, i64, f64)> { list(&s.pages()["systems"]).iter().map(|sy| (num(&sy["m1"]) as i64, num(&sy["m2"]) as i64, num(&sy["page"]) as i64, (num(&sy["y"]) * 1000.0).round() / 1000.0)).collect() }
fn starts(s: &Session) -> BTreeSet<i64> { lines(s).iter().map(|l| l.0).collect() }
fn point(s: &Session, m: usize, si: usize) -> P { s.bar_point_at(m + 1, 0.8, si, 3.5) }
/// the Clear formatting item of a menu: its number, label, greyed
fn clear_item(menu: &str) -> Option<(usize, String, bool)> {
    menu_items(menu).into_iter().enumerate().find_map(|(i, (p, f))| { let leaf = p.rsplit('>').next().unwrap().to_string(); leaf.starts_with("Clear formatting").then(|| (i + 1, leaf, f.contains('#'))) })
}
fn layout_menu(s: &Session) -> String { s.tab_menu("layout", Pick::At(0)); s.win(|w| w.last_menu.clone()) }
fn last_undo(s: &Session) -> String { s.undo().last().cloned().unwrap_or_default() }
fn set(of: &[&str]) -> BTreeSet<String> { of.iter().map(|x| x.to_string()).collect() }

#[test]
fn clear_formatting() {
    let _one = alone();
    let s = session(set_by_hand(BREAKS, &gaps(), WIDTHS, SPACES));
    let before = lines(&s);
    assert!([5, 9, 13, 15, 24].iter().all(|b| starts(&s).contains(b)), "{before:?}");
    // (bars 6-14 selected, then the ribbon's Clear formatting)
    s.click(point(&s, 5, 2));
    s.click_with(point(&s, 13, 2), LMB | SHIFT);
    let undos = s.undo().len();
    s.press("clear_format");
    assert_eq!(breaks(&s), set(&["3:line", "14:hold", "22:line"]), "the breaks after bars 6-14 gone; before them (after bar 4) and after them kept");
    assert_eq!(words(&s.data("line_gaps"), ';'), set(&["23:line=2.5"]), "the room by hand on the lines holding them gone; bar 24's kept");
    assert_eq!(words(&s.data("bar_widths"), ';'), set(&["100:1.4"]), "bars 6 and 8 as the score spaces them; bar 26 still wider");
    assert_eq!(s.data("note_space"), "100:2", "the room before the notes of bars 6 and 14 gone; bar 26's kept");
    assert!(last_undo(&s) == "clear formatting" && s.undo().len() == undos + 1, "one undo step: {:?}", s.undo());
    s.idle(2);
    let got = lines(&s);
    let want = { let w = session(set_by_hand("3:line 14:hold 22:line", "23:line=2.5;", "100:1.4", "100:2")); lines(&w) };
    s.front();
    assert_eq!(got, want, "the lines as a score with only what's left set by hand lays them out");
    assert!(starts(&s).contains(&5) && ![9, 13, 15].iter().any(|b| starts(&s).contains(b)), "{:?}", lines(&s));

    s.keys(&[26]);
    assert_eq!(breaks(&s), words(BREAKS, ' '), "Ctrl+Z: the breaks back");
    assert_eq!(words(&s.data("line_gaps"), ';'), words(&gaps(), ';'), "...the room");
    assert_eq!(words(&s.data("bar_widths"), ';'), words(WIDTHS, ';'), "...the widths");
    assert_eq!(s.data("note_space"), SPACES, "...the room before notes");
    assert_eq!(lines(&s).iter().map(|l| (l.0, l.1, l.2)).collect::<Vec<_>>(), before.iter().map(|l| (l.0, l.1, l.2)).collect::<Vec<_>>(), "...the lines as they were");

    let menu = { s.menu(point(&s, 8, 2), 0); s.win(|w| w.last_menu.clone()) };
    let it = clear_item(&menu).unwrap_or_else(|| panic!("{menu}"));
    assert!(it.1 == "Clear formatting (bars 6-14)" && !it.2, "a selected bar's menu: Clear formatting for the selection: {it:?}");
    let l = clear_item(&layout_menu(&s)).unwrap();
    assert!(l.1 == "Clear formatting (bars 6-14)" && !l.2, "...Layout's the same: {l:?}");
    s.menu(point(&s, 8, 2), Pick::At(it.0));
    s.idle(1);
    assert_eq!((breaks(&s), last_undo(&s)), (set(&["3:line", "14:hold", "22:line"]), "clear formatting".into()), "...chosen");
    let undos = s.undo().len();
    s.press("clear_format");
    assert!(s.undo().len() == undos && s.notice().is_some_and(|t| t.contains("nothing set by hand on bars 6-14")), "again, with nothing to clear: a notice, no undo step: {:?}", s.notice());
}

#[test]
fn nothing_selected() {
    let _one = alone();
    let s = session(set_by_hand(BREAKS, &gaps(), WIDTHS, SPACES));
    s.press("clear_format");
    assert_eq!(breaks(&s), words(BREAKS, ' '), "no selection: the button does nothing");
    assert!(clear_item(&layout_menu(&s)).unwrap().2, "...greyed, as Layout's item");
}

#[test]
fn a_system_made_by_hand_cleared() {
    let _one = alone();
    let s = session(bars());
    let plain = lines(&s);
    s.act("make_system", json!({ "m1": 2, "m2": 15 }));
    s.idle(1);
    s.click(point(&s, 2, 2));
    s.click_with(point(&s, 15, 2), LMB | SHIFT);
    s.press("clear_format");
    assert_eq!(s.data("breaks"), "1:line", "its bars cleared: the line break before them kept");
    let got = lines(&s);
    assert!((got[0].0, got[0].1) == (1, 2) && got[1].0 == 3 && got.len() <= plain.len() + 1, "...they flow again: {got:?} {plain:?}");
}
