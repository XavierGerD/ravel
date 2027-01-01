//! Even layout (Optimize) and Fit to page: a line's shown staves spaced evenly between its first's top and its last's
//! foot (a grand staff, or a piano's hands on two tracks, one block, its own spacing kept; one-line percussion by its
//! line; a line's top under staves hidden kept), a page too full squeezed by each gap's share; the lines spread down a
//! page, or a page's lone line's staves spread to its foot; again: nothing to do, said so.
use crate::common;
use common::*;
use std::collections::BTreeMap;

fn session(p: Project) -> Session { let s = Session::new(p.setting("page", "1")); s.idle(3); s }
/// a staff's key in the room by hand: its track's GUID (the layout has its handle, in hex), its part of a grand staff
fn staff_id(s: &Session, st: &Value) -> String {
    let t = usize::from_str_radix(&str_of(&st["track"]), 16).unwrap_or_else(|_| panic!("{}", st["track"]));
    format!("{}:{}", s.h.track_guid(Track(t as *mut std::ffi::c_void)).unwrap(), st["grand_part"].as_i64().unwrap_or(0))
}
/// the room by hand kept: key -> spaces
fn line_gaps(s: &Session) -> BTreeMap<String, f64> {
    s.data("line_gaps").split(';').filter_map(|e| { let (k, v) = e.split_once('=')?; Some((k.to_string(), v.parse().ok()?)) }).collect()
}
/// room by hand over these staves (from 1) on line k's first bar (from 1), as a drag gives it
fn set_gaps(s: &Session, line: usize, room: &[(usize, f64)]) {
    let (lay, sy) = (s.layout(), list(&s.pages()["systems"])[line - 1].clone());
    let mut kept = line_gaps(s);
    for &(i, g) in room { kept.insert(format!("{}:{}", num(&sy["m1"]) as i64 - 1, staff_id(s, &lay["staves"][i - 1])), g); }
    let text: String = kept.iter().map(|(k, v)| format!("{k}={v};")).collect();
    s.h.project_set_bytes("ScoreEditor", "line_gaps", text.as_bytes());
    // (an undo step of its own, the layout's mirror on the master track with it, as the editor's drags make)
    s.h.track_set_bytes(s.h.master_track().unwrap(), score_core::history::FIELD, &score_core::history::encode(s.h));
    s.h.undo_point("Score Editor: room by hand", -1);
    s.idle(3);
}
/// each line's shown staves as drawn: (top, foot, staff); one-line percussion: its line
fn boxes_of(s: &Session, k: usize) -> Vec<(f64, f64, usize)> {
    let p = s.placed();
    let sy = &p.systems()[k];
    list(&p.lay["staves"]).iter().enumerate().filter_map(|(i, st)| {
        let top = num(&st["top"]) - p.staff_dy(sy, i + 1)?;
        Some(if st["clef"] == "percussion" { (top + 2.0, top + 2.0, i + 1) } else { (top, top + 4.0, i + 1) })
    }).collect()
}
fn boxes(s: &Session) -> Vec<(f64, f64, usize)> { boxes_of(s, 0) }
fn lines(s: &Session) -> Vec<(i64, Vec<(f64, f64, usize)>)> { let n = s.placed().systems().len(); (0..n).map(|k| (num(&list(&s.pages()["systems"])[k]["m1"]) as i64, boxes_of(s, k))).collect() }
fn gaps(b: &[(f64, f64)]) -> Vec<f64> { b.windows(2).map(|w| w[1].0 - w[0].1).collect() }
fn even(g: &[f64], by: f64) -> bool { g.iter().cloned().fold(f64::MIN, f64::max) - g.iter().cloned().fold(f64::MAX, f64::min) < by }
fn spans(b: &[(f64, f64, usize)]) -> Vec<(f64, f64)> { b.iter().map(|x| (x.0, x.1)).collect() }
/// these boxes, those from a to b (from 0) taken as one block
fn block(b: &[(f64, f64, usize)], a: usize, z: usize) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = b[..a].iter().map(|x| (x.0, x.1)).collect();
    v.push((b[a].0, b[z].1));
    v.extend(b[z + 1..].iter().map(|x| (x.0, x.1)));
    v
}
fn ends_kept(a: &[(f64, f64, usize)], b: &[(f64, f64, usize)]) -> bool { (a[0].0 - b[0].0).abs() < 0.01 && (a.last().unwrap().1 - b.last().unwrap().1).abs() < 0.01 }
fn close(a: &[(f64, f64, usize)], b: &[(f64, f64, usize)]) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x.0 - y.0).abs() < 0.01 && (x.1 - y.1).abs() < 0.01) }
fn same(a: &BTreeMap<String, f64>, b: &BTreeMap<String, f64>) -> bool { a.keys().eq(b.keys()) && a.iter().all(|(k, v)| (b[k] - v).abs() < 1e-5) }
fn press(s: &Session, name: &str) {
    s.press(name);
    s.idle(3);
    assert!(!s.message().is_some_and(|m| m.to_lowercase().contains("failed")), "{:?}", s.message());
}
fn optimize(s: &Session) { press(s, "optimize") }
fn fit_page(s: &Session) { press(s, "fit_page") }
fn notes(bars: i64, len: i64, p: i32) -> Vec<N> { (0..bars).map(|b| n(b * 3840, b * 3840 + len, p)).collect() }

#[test]
fn staves_spaced_evenly() {
    let _one = alone();
    let s = session(project((1..=4).map(|i| track(&format!("Staff {i}"), vec![item(0.0, 24.0, &notes(6, 480, 55 + i * 5))])).collect()).data("breaks", "5:page"));
    set_gaps(&s, 1, &[(2, 9.0), (3, -5.0), (4, 4.0)]);
    let before = boxes(&s);
    assert!(!even(&gaps(&spans(&before)), 0.1));
    let undos = s.undo().len();
    optimize(&s);
    let after = boxes(&s);
    assert!(ends_kept(&after, &before) && even(&gaps(&spans(&after)), 0.02) && s.undo().len() == undos + 1,
            "Even layout spaces the shown staves equally, the ends kept, one undo step: {before:?} {after:?}");
    let saved = line_gaps(&s);
    optimize(&s);
    assert!(same(&line_gaps(&s), &saved) && s.undo().len() == undos + 1, "...again: as it is");
}

#[test]
fn a_grand_staff_as_one_block() {
    let _one = alone();
    let s = session(project(vec![track("Piano", vec![item(0.0, 8.0, &[n(0, 3840, 72), n(0, 3840, 50)])]), track("Cello", vec![item(0.0, 8.0, &[n(0, 3840, 43)])]),
                                 track("Bass", vec![item(0.0, 8.0, &[n(0, 3840, 36)])])]));
    set_gaps(&s, 1, &[(2, 7.0), (3, -4.0), (4, 5.0)]);
    let inner: BTreeMap<String, f64> = line_gaps(&s).into_iter().filter(|(k, _)| k.ends_with(":2")).collect();
    assert!(!inner.is_empty());
    let before = boxes(&s);
    optimize(&s);
    let after = boxes(&s);
    let saved = line_gaps(&s);
    assert!(inner.iter().all(|(k, v)| (saved.get(k).copied().unwrap_or(0.0) - v).abs() < 1e-5), "its own spacing kept: {inner:?} {saved:?}");
    assert!(ends_kept(&after, &before) && ((after[1].0 - after[0].0) - (before[1].0 - before[0].0)).abs() < 0.01 && even(&gaps(&block(&after, 0, 1)), 0.02),
            "Even layout takes a grand staff as one block: {before:?} {after:?}");
    optimize(&s);
    assert!(close(&boxes(&s), &after) && same(&line_gaps(&s), &saved), "...again: as it is");
}

/// a flute, a piano's hands on two tracks (a folder named Piano), a cello and a bass: notes in these bars, items this long
fn hands(bars: i64, len: f64) -> Project {
    let (hi, lo) = (notes(bars, 960, 72), notes(bars, 960, 43));
    project(vec![track("Flute", vec![item(0.0, len, &hi)]), track("Piano", vec![]), track("R.H.", vec![item(0.0, len, &hi)]).within(1),
                 track("L.H.", vec![item(0.0, len, &lo)]).within(1), track("Cello", vec![item(0.0, len, &lo)]), track("Bass", vec![item(0.0, len, &lo)])])
}

#[test]
fn a_piano_on_two_tracks_as_one_block() {
    let _one = alone();
    let s = session(hands(4, 16.0));
    let staves = list(&s.layout()["staves"]);
    assert!(staves.len() == 5 && staves[1]["brace"] == 2 && !staves[1]["group"].is_null() && !staves[2]["group"].is_null() && staves[1]["grand_part"].as_i64().unwrap_or(0) == 0,
            "braced as one instrument: {staves:?}");
    set_gaps(&s, 1, &[(2, 6.0), (3, -3.0), (4, 5.0), (5, -2.0)]);
    let before = boxes(&s);
    let lh = format!("{}:{}", num(&list(&s.pages()["systems"])[0]["m1"]) as i64 - 1, staff_id(&s, &staves[2]));
    optimize(&s);
    let after = boxes(&s);
    let saved = line_gaps(&s);
    assert!(saved.contains_key(&lh), "its hands' room by hand kept (-3: as far as it goes, a space left): {lh} {saved:?}");
    assert!(ends_kept(&after, &before) && ((after[2].0 - after[1].0) - (before[2].0 - before[1].0)).abs() < 0.01 && even(&gaps(&block(&after, 1, 2)), 0.02),
            "spaced as one block: {before:?} {after:?}");
    optimize(&s);
    assert!(close(&boxes(&s), &after) && same(&line_gaps(&s), &saved), "...again: as it is");
}

#[test]
fn a_squeezed_grand_staff_kept_as_drawn() {
    let _one = alone();
    // (a page too full: its 28 bars made into one page, room by hand inside the piano on every line; stems of 3.5
    // spaces, or it isn't)
    let s = session(hands(28, 56.0).setting("stem_len", "3.5"));
    let natural = lines(&s);
    s.act("make_page", json!({ "m1": 0, "m2": 27 }));
    s.idle(3);
    for k in 1..=s.placed().systems().len() { set_gaps(&s, k, &[(3, 4.0)]); }
    let before = lines(&s);
    assert!(list(&s.pages()["systems"]).iter().all(|sy| sy["page"] == 1) && before.len() >= 3, "made into one page: {}", s.data("breaks"));
    let inner = natural[0].1[2].0 - natural[0].1[1].0 + 4.0;
    for (_, b) in &before {
        assert!(b[2].0 - b[1].0 < inner - 0.1 && gaps(&spans(b)).iter().cloned().fold(f64::MIN, f64::max) > 1.1, "drawn closer, not all at the least: {b:?}");
    }
    optimize(&s);
    let after = lines(&s);
    assert_eq!(after.iter().map(|l| l.0).collect::<Vec<_>>(), before.iter().map(|l| l.0).collect::<Vec<_>>());
    for ((m1, b), (_, a)) in before.iter().zip(&after) {
        assert!(a.iter().map(|x| x.2).eq(1..=5) && b.iter().map(|x| x.2).eq(1..=5), "line {m1}: {b:?} {a:?}");
        assert!(ends_kept(a, b) && ((a[2].0 - a[1].0) - (b[2].0 - b[1].0)).abs() < 0.01 && even(&gaps(&block(a, 1, 2)), 0.02),
                "line {m1}: Even layout keeps the squeezed grand staff as drawn, the gaps around it even: {b:?} {a:?}");
    }
}

#[test]
fn a_line_s_top_under_hidden_staves() {
    let _one = alone();
    let all = notes(4, 960, 72);
    let later: Vec<N> = (2..4).map(|b| n(b * 3840, b * 3840 + 960, 72)).collect();
    let s = session(project(vec![track("Flute", vec![item(0.0, 16.0, &later)]), track("Oboe", vec![item(0.0, 16.0, &all)]), track("Cello", vec![item(0.0, 16.0, &all)]),
                                 track("Bass", vec![item(0.0, 16.0, &all)])]).data("breaks", "1:line").data("hide_staves", "0"));
    set_gaps(&s, 1, &[(2, 3.0), (3, 4.0), (4, -2.0)]);
    let b = boxes(&s);
    assert_eq!(b.iter().map(|x| x.2).collect::<Vec<_>>(), [2, 3, 4]);
    optimize(&s);
    let a = boxes(&s);
    assert!(ends_kept(&a, &b) && even(&gaps(&spans(&a)), 0.02), "Even layout keeps a line's top under hidden staves: {b:?} {a:?}");
}

#[test]
fn one_line_percussion_by_its_line() {
    let _one = alone();
    let s = session(project(vec![track("Flute", vec![item(0.0, 8.0, &[n(0, 3840, 72)])]), track("Triangle", vec![item(0.0, 8.0, &[n(0, 3840, 81)])]),
                                 track("Cello", vec![item(0.0, 8.0, &[n(0, 3840, 43)])])]));
    set_gaps(&s, 1, &[(2, 8.0), (3, -3.0)]);
    let before = boxes(&s);
    optimize(&s);
    let after = boxes(&s);
    assert!(ends_kept(&after, &before) && (after[1].1 - after[1].0).abs() < 0.01 && even(&gaps(&spans(&after)), 0.02), "one-line percussion spaced by its line: {before:?} {after:?}");
}

/// a page's height for its lines, in spaces (pages.rs's metrics)
fn page_height(s: &Session) -> f64 { (297.0 - 2.0 * 12.0) / (num(&s.st()["staff_mm"]) / 4.0) }
/// the lines: (page, y, height)
fn placed_lines(s: &Session) -> Vec<(i64, f64, f64)> { let h = num(&s.layout()["height"]); list(&s.pages()["systems"]).iter().map(|sy| (num(&sy["page"]) as i64, num(&sy["y"]), sy["h"].as_f64().unwrap_or(h))).collect() }

#[test]
fn fit_to_page() {
    let _one = alone();
    let s = session(flute(32.0, &notes(8, 960, 60)).data("breaks", "1:line 2:line 3:line").data("line_gaps", "2:line=8;3:line=-3;"));
    assert!(placed_lines(&s).iter().filter(|l| l.0 == 1).count() >= 3);
    fit_page(&s);
    let after: Vec<_> = placed_lines(&s).into_iter().filter(|l| l.0 == 1).collect();
    let page_h = page_height(&s);
    let last = after.last().unwrap();
    let g: Vec<f64> = after.windows(2).map(|w| w[1].1 - (w[0].1 + w[0].2)).collect();
    assert!(after[0].1.abs() < 0.02 && (last.1 + last.2 - (page_h - 0.01)).abs() < 0.03 && even(&g, 0.03), "Fit to page spreads the page's lines from top to foot: {after:?} {page_h}");
}

/// n staves of 8 bars, the staves this many mm apart; room by hand on the first line
fn alone_on_a_page(staves: i32, staff_mm: &str) -> Project {
    project((1..=staves).map(|i| track(&format!("Staff {i}"), vec![item(0.0, 32.0, &notes(8, 960, 55 + i * 2))])).collect()).setting("staff_mm", staff_mm)
}
/// line k's (from 0) staves' tops, as drawn
fn tops(s: &Session, k: usize) -> Vec<f64> { let p = s.placed(); let sy = &p.systems()[k]; list(&p.lay["staves"]).iter().enumerate().map(|(i, st)| num(&st["top"]) - p.staff_dy(sy, i + 1).unwrap_or(0.0)).collect() }

#[test]
fn a_page_s_only_line_spread_to_its_foot() {
    let _one = alone();
    // (a page each line, as an orchestra's: nothing to spread between lines, so its staves are, the same more over
    // each, the line down to the page's foot; uneven room by hand kept, the same more on each gap)
    let s = session(alone_on_a_page(8, "12"));
    set_gaps(&s, 1, &[(2, 3.0), (3, -1.0), (4, 2.0), (5, 0.0), (6, 1.0), (7, 0.0), (8, 2.0)]);
    let page_h = page_height(&s);
    let l = placed_lines(&s);
    let pages: Vec<i64> = l.iter().map(|x| x.0).collect();
    assert!(l.len() >= 2 && pages == (1..=l.len() as i64).collect::<Vec<_>>() && l.iter().all(|x| 0.5 * page_h <= x.2 && x.2 < page_h - 1.0), "a page each line: {l:?} {page_h}");
    let tops0: Vec<Vec<f64>> = (0..l.len()).map(|k| tops(&s, k)).collect();
    let gaps0 = s.data("line_gaps");
    let undos = s.undo().len();
    fit_page(&s);
    assert!(s.undo().len() == undos + 1 && s.undo().last().unwrap() == "fit systems to page", "{:?}", s.undo());
    let l = placed_lines(&s);
    assert_eq!(l.iter().map(|x| x.0).collect::<Vec<_>>(), pages);
    for (k, x) in l.iter().enumerate() {
        assert!(x.1.abs() < 0.02 && (x.1 + x.2 - (page_h - 0.01)).abs() < 0.03, "line {k} to the page's foot: {l:?} {page_h}");
        let t = tops(&s, k);
        let more: Vec<f64> = (0..t.len() - 1).map(|i| (t[i + 1] - t[i]) - (tops0[k][i + 1] - tops0[k][i])).collect();
        assert!((t[0] - tops0[k][0]).abs() < 0.01 && more.iter().cloned().fold(f64::MAX, f64::min) > 1.0 && even(&more, 0.02), "line {k}: the same more over each staff: {more:?}");
    }
    fit_page(&s);
    assert!(s.undo().len() == undos + 1 && s.notice().as_deref() == Some("Fit to page: the pages are filled already."), "again: said so, no undo step: {:?}", s.notice());
    s.keys(&[26]);
    assert!(s.data("line_gaps") == gaps0 && tops(&s, 0).iter().zip(&tops0[0]).all(|(a, b)| (a - b).abs() < 0.01), "Ctrl+Z: the room by hand as it was");
}

#[test]
fn a_short_lone_line_left_alone() {
    let _one = alone();
    let s = session(alone_on_a_page(2, "4").data("breaks", "3:page"));
    let l = placed_lines(&s);
    assert!(l.iter().map(|x| x.0).eq([1, 2]) && l.iter().all(|x| x.2 < 0.5 * page_height(&s)), "{l:?}");
    let undos = s.undo().len();
    fit_page(&s);
    assert!(s.undo().len() == undos && s.notice().is_some_and(|t| t.contains("Fit to page: nothing to move")), "a short lone line left as it is, said so: {:?}", s.notice());
}
