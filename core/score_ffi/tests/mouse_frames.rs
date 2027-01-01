//! The mouse at a frame, done whole by the core (mouse_acts.rs): a note dragged, one step; the wheel, and over a dialog;
//! the ribbon's tab clicked and right-clicked; a release and a right press in one frame; the radial menu as the window
//! loses the focus; the scrollbars dragged and pressed.
use crate::common;
use common::*;

fn session() -> Session {
    let s = Session::new(flute(60.0, &(0..120).map(|i| n(i * Q, (i + 1) * Q, 72 + (i % 7) as i32)).collect::<Vec<_>>()).setting("page", "1").size(1100.0, 500.0));
    s.idle(3);
    s
}
fn note(s: &Session, i: usize) -> P { s.hit_center(&s.find(json!({ "ids": true }))[i]) }
fn at(s: &Session, p: P, cap: i64) { s.mouse(p, cap) }
fn scroll(s: &Session) -> (f64, f64) { let st = s.st(); (num(&st["scroll_x"]), num(&st["scroll_y"])) }

#[test]
fn a_note_dragged_one_step() {
    let _one = alone();
    let s = session();
    let (x, y) = note(&s, 2);
    for (p, cap) in [((x, y), LMB), ((x, y - 5.0), LMB), ((x, y - 5.0), LMB), ((x, y - 5.0), 0)] { at(&s, p, cap) }
    assert_eq!(s.undo().len(), 1);
}

#[test]
fn the_wheel_and_a_dialog() {
    let _one = alone();
    let s = session();
    let y0 = scroll(&s).1;
    s.win(|w| { (w.mx, w.my) = (600.0, 300.0); w.wheel = -120.0 });
    s.frame();
    let y1 = scroll(&s).1;
    s.win(|w| { w.by_hand = true; w.input = None });
    s.act("page_setup", json!({}));
    s.idle(1);
    s.win(|w| w.wheel = -120.0);
    s.frame();
    let y2 = scroll(&s).1;
    s.keys(&[ESC]);
    s.idle(2);
    assert!(y1 != y0 && y2 == y1 && scroll(&s).1 == y1 && s.win(|w| w.wheel) == 0.0, "scrolled; over a dialog not, then or once it's closed: {y0} {y1} {y2} {}", scroll(&s).1);
}

#[test]
fn the_ribbon_s_tab_clicked_and_right_clicked() {
    let _one = alone();
    let s = session();
    let b = s.button("tab:layout").expect("the Layout tab");
    s.click(b);
    assert_eq!(s.st()["ribbon_tab"], "layout");
    s.win(|w| { w.menu_log.clear(); w.menu = Pick::None });
    at(&s, b, RMB);
    at(&s, b, 0);
    assert_eq!(s.win(|w| w.menu_log.len()), 1, "its menu shown, once");
}

#[test]
fn a_release_and_a_right_press_in_one_frame() {
    let _one = alone();
    let s = session();
    let (x, y) = note(&s, 2);
    for (p, cap) in [((x, y), LMB), ((x, y - 5.0), LMB), ((x, y - 5.0), LMB)] { at(&s, p, cap) }
    s.win(|w| { w.menu = Pick::None; w.last_menu.clear() });
    at(&s, (x, y - 5.0), RMB);
    let one = (s.undo().len(), s.win(|w| w.last_menu.is_empty()));
    at(&s, (x, y - 5.0), RMB);
    let two = (s.undo().len(), s.win(|w| !w.last_menu.is_empty()));
    at(&s, (x, y - 5.0), 0);
    assert!(one == (1, true) && two == (1, true), "moved, then the menu at the next frame: {one:?} {two:?}");
}

#[test]
fn the_radial_menu_as_the_window_loses_the_focus() {
    let _one = alone();
    let s = Session::new(flute(60.0, &(0..120).map(|i| n(i * Q, (i + 1) * Q, 72 + (i % 7) as i32)).collect::<Vec<_>>()).setting("page", "1").setting("radial_menu", "1").size(1100.0, 500.0));
    s.idle(3);
    let p = note(&s, 4);
    s.win(|w| w.focus = true);
    at(&s, p, RMB);
    s.idle(1);
    let open = !s.st()["radial"].is_null();
    s.win(|w| w.focus = false);
    at(&s, p, RMB);
    let gone = s.st()["radial"].is_null();
    s.win(|w| w.focus = true);
    at(&s, p, 0);
    assert!(open && gone && s.undo().is_empty(), "closed, nothing done: {open} {gone} {:?}", s.undo());
}

#[test]
fn the_scrollbars() {
    let _one = alone();
    let s = session();
    at(&s, (1093.0, 200.0), 0);
    at(&s, (1093.0, 200.0), LMB);
    let y0 = scroll(&s).1;
    at(&s, (1093.0, 230.0), LMB);
    let y1 = scroll(&s).1;
    at(&s, (1093.0, 260.0), LMB);
    let y2 = scroll(&s).1;
    at(&s, (1093.0, 260.0), 0);
    s.idle(2);
    assert!(y0 < y1 && y1 < y2 && y2 == scroll(&s).1, "the one down the side held: the pages follow, left there: {y0} {y1} {y2}");
    let x0 = scroll(&s).0;
    at(&s, (1070.0, 493.0), LMB);
    let x1 = scroll(&s).0;
    at(&s, (1070.0, 493.0), 0);
    assert!(x1 > x0 && scroll(&s).1 == y2, "the one across: its track pressed, the pages there: {x0} {x1}");
    assert!(s.undo().is_empty() && s.notes().iter().all(|n| !n.sel), "no edit made, nothing selected");
}
