//! The pages while editing: a line's notes, the staff's size, the view kept or following, names, breaks' marks, barlines; the same edits twice.
use crate::common;
use common::draw::{Kind, Op};
use common::edit::*;
use common::*;

fn paged(bars: i64) -> Project { flute(2.0 * bars as f64, &run_of(0, 4 * bars, |i| 60 + (i * 3) % 14)) }
fn wide() -> Project { paged(100).setting("space", "4").size(1100.0, 900.0) }
/// the pages' corners, from the left
fn papers(s: &Session) -> Vec<(i64, i64)> {
    let mut v: Vec<(i64, i64)> = s.ops().iter().filter(|o| o.is(Kind::Rect) && o.colour() == [1.0; 3] && o.h > 300.0).map(|o| (o.x.round() as i64, o.y.round() as i64)).collect();
    v.sort();
    v.dedup();
    v
}
fn wheel(s: &Session, n: usize) { for _ in 0..n { s.win(|w| (w.mx, w.my, w.wheel) = (600.0, 464.0, -120.0)); s.frame(); } }
/// how many of the heads are on a line (from 1)
fn on_line(s: &Session, l: usize) -> Vec<P> { let p = s.placed(); s.heads().into_iter().filter(|&h| p.system_at(h) == l).collect() }

both! {
fn a_note_on_the_second_line() {
    let s = edit(paged(24));
    let (first, second) = (on_line(&s, 1), on_line(&s, 2));
    assert!(!first.is_empty() && !second.is_empty());
    s.click(second[0]);
    assert_eq!(s.selected(0), [first.len() as i64 * Q]);
    s.type_in("5|0|3");
    s.tab_menu("layout", "Page setup");
    s.idle(2);
    assert_eq!(s.setting("staff_mm"), "5");
    assert!(on_line(&s, 1).len() > first.len(), "a smaller staff: more on a line");
}

fn the_view_stays_for_an_edit() {
    let s = edit(paged(24));
    wheel(&s, 6);
    let top = papers(&s)[0].1;
    assert!(top < 50, "{top}");
    let h = s.heads().into_iter().min_by(|a, b| (a.1 - 300.0).abs().total_cmp(&(b.1 - 300.0).abs())).unwrap();
    s.click(h);
    s.typed("nc");
    s.keys(&[ESC]);
    assert_eq!(papers(&s)[0].1, top, "a line in view: nothing scrolled");
    s.h.set_edit_cursor(0.5, false, false);
    s.h.play();
    s.idle(3);
    assert!(papers(&s)[0].1 > top, "playing the first line: brought into view");
}
}

#[test]
fn pages_side_by_side() {
    let _one = alone();
    let s = Session::new(wide());
    s.idle(3);
    let p0 = papers(&s);
    assert!(p0.len() >= 2 && p0.iter().all(|p| p.1 == p0[0].1), "{p0:?}");
    wheel(&s, 4);
    let p1 = papers(&s);
    assert!(p1[0].1 == p0[0].1 && (p0[0].0 - p1[0].0) % (p0[1].0 - p0[0].0) != 0, "the wheel: along the row: {p0:?} {p1:?}");
    s.h.set_edit_cursor(190.0, false, false);
    s.h.play();
    s.idle(20);
    let p2 = papers(&s);
    assert!(p2.last().unwrap().0 < p1.last().unwrap().0, "its last page played: brought into view: {p1:?} {p2:?}");
}

#[test]
fn names_on_the_next_pages() {
    let _one = alone();
    // (its name in full on the first page, short on the others, their column narrower)
    let s = Session::new(wide());
    s.idle(3);
    let named = |s: &Session| {
        let (p, l) = (s.placed(), s.texts());
        l.iter().filter(|o| ["Flute", "Fl.", "Flt"].contains(&o.s.as_str())).filter_map(|o| { let k = p.system_at((o.x, o.y + o.size / 2.0)); (k > 0).then(|| (num(&p.systems()[k - 1]["page"]) as i64, o.s.clone())) }).collect::<Vec<_>>()
    };
    let v = named(&s);
    assert!(v.iter().any(|n| n.0 == 1) && v.iter().any(|n| n.0 > 1) && v.iter().all(|n| n.1 == if n.0 == 1 { "Flute" } else { "Fl." }), "{v:?}");
    let p = s.placed();
    // (from a line's left to its first note)
    let start = |k: usize| { let r = p.system_rect(&p.systems()[k]); let h = on_line(&s, k + 1); h.iter().map(|h| h.0).fold(f64::MAX, f64::min) - r.0 };
    let later: Vec<usize> = (0..p.systems().len()).filter(|&k| p.systems()[k]["page"] == 2 && !on_line(&s, k + 1).is_empty()).collect();
    assert!(!later.is_empty() && later.iter().all(|&k| start(k) < start(0)));
    drop(s);
    let s = Session::new({ let mut p = wide(); p.tracks[0] = p.tracks[0].clone().data("abbr", "Flt"); p });
    s.idle(3);
    let v = named(&s);
    assert!(v.iter().any(|n| n.1 == "Flt") && v.iter().any(|n| n.1 == "Flute") && !v.iter().any(|n| n.1 == "Fl."), "its own abbreviation: {v:?}");
}

#[test]
fn breaks_marked_and_taken_away() {
    let _one = alone();
    let s = Session::new(paged(24).data("breaks", "1:line 3:page"));
    s.idle(3);
    // (their marks over the score, not in its lines: an arrow's 4 strokes, a page's 7)
    let marks = || s.ops().into_iter().filter(|o| o.is(Kind::Line) && o.coloured([0.45; 3]) && near(o.c[3], 0.45)).collect::<Vec<Op>>();
    let m = marks();
    assert!(m.len() == 11 && m.iter().all(|o| o.over), "{}", m.len());
    // (the first line's: at its end, over its staff)
    let p = s.placed();
    let (sy, sp) = (p.systems()[0].clone(), p.sp);
    let r = p.system_rect(&sy);
    s.click((r.4 + (num(&sy["xb"]) - 1.4) * sp, r.5 + (num(&p.lay["staves"][0]["top"]) - 2.6) * sp));
    assert_eq!(s.st()["sel_break"], 1);
    s.keys(&[DELETE]);
    s.idle(2);
    assert_eq!((s.data("breaks").as_str(), s.last_undo().as_str(), marks().len()), ("3:page", "remove line break", 7));
}

// ---- three instruments ----

fn trio() -> Project {
    let line = |base: i64, bars: i64| run_of(0, bars, |i| base + (i * 5) % 12);
    let mut fl = line(72, 60);
    fl[3] = n(3 * Q, 5 * Q, 77);                               // (tied over the first barline)
    fl.remove(4);
    project(vec![track("Flute", vec![item(0.0, 40.0, &fl)]), track("Violin", vec![item(0.0, 40.0, &line(64, 64))]), track("Cello", vec![item(0.0, 40.0, &line(48, 64))])])
}

both! {
fn the_same_edits_twice() {
    type Step = fn(&Session, &[P]);
    let steps: [(&str, Step); 16] = [
        ("a click on a note", |s, h| s.click(h[2])), ("Shift+click on another", |s, h| s.click_with(h[7], LMB | SHIFT)),
        ("Ctrl+click on the first", |s, h| s.click_with(h[2], LMB | CTRL)), ("Up", |s, _| s.keys(&[UP])),
        ("Alt+4", |s, _| s.typed_with("4", ALT)), ("Ctrl+Z", |s, _| s.keys(&[26])), ("Esc", |s, _| s.keys(&[ESC])),
        ("the tied note's second head", |s, h| s.click(h[4])), ("Right", |s, _| s.keys(&[RIGHT])),
        ("a click between notes", |s, h| s.click((h[1].0 + 14.0, h[1].1))), ("Right, a bar", |s, _| s.keys(&[RIGHT])), ("Up, a bar", |s, _| s.keys(&[UP])),
        ("a rubber band", |s, h| s.drag((h[0].0 - 8.0, h[0].1 - 40.0), (h[5].0 + 8.0, h[0].1 + 40.0))), ("Delete", |s, _| s.keys(&[DELETE])),
        ("Ctrl+A", |s, _| s.keys_with(&[CTRL_A], CTRL)), ("a click on empty paper", |s, h| s.click((h[0].0, 75.0)))];
    let through = || {
        let s = edit(trio());
        steps.iter().map(|(name, act)| {
            act(&s, &s.heads());
            s.idle(2);
            let midi: Vec<_> = (0..3).flat_map(|t| s.notes_of(t).into_iter().map(move |n| (t, n.s, n.e, n.p, n.sel))).collect();
            (*name, s.heads(), midi)
        }).collect::<Vec<_>>()
    };
    let (a, b) = (through(), through());
    for (x, y) in a.iter().zip(&b) { assert!(x == y, "after {}", x.0) }
    let changes = a.windows(2).filter(|w| w[0].2 != w[1].2).count();
    assert!(changes >= 8, "{changes}");
}
}

#[test]
fn each_line_its_own_barlines() {
    let _one = alone();
    for space in ["5.3", "6.1", "6.9", "7.7", "8.69"] {
        let s = Session::new(trio().setting("space", space).size(1400.0, 4000.0));
        s.idle(4);
        let bars = num(&s.pages()["systems"].as_array().unwrap().last().unwrap()["m2"]) as usize;
        let l = s.sent();
        // (a line's staff space, by its staff lines)
        let count: usize = l.iter().map(|l| {
            let y = l.staff_lines();
            let sp = y[1] - y[0];
            let mut x: Vec<i64> = l.numbers("R").iter().filter(|r| r[3] >= 3.9 * sp && r[2] <= 0.6 * sp).map(|r| (r[0] * 1000.0).round() as i64).collect();
            x.sort();
            x.dedup();
            x.len()
        }).sum();
        // (and the last barline's thick line, and each line's start)
        assert!(l.len() >= 2);
        assert_eq!(count, bars + 1 + l.len(), "at {space}: each once, none of the line before's");
    }
}
