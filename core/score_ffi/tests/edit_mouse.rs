//! The mouse on the score and around it: notes, barlines, a trill's end dragged, the rubber band, note input, the
//! palette, signatures and hidden markings, playing with bars selected.
use crate::common;
use common::draw::{glyph, Kind, Op};
use common::edit::*;
use common::*;

both! {
fn notes_up_to_one_and_the_cursor() {
    let s = edit(scale());
    s.pick(5);
    s.click_with(s.heads()[1], LMB | SHIFT);
    assert_eq!(s.selected(0), [960, 1920, 2880, 3840, 4800], "Shift+click: from the last one clicked");
    s.typed("y");
    assert!(near(s.h.edit_cursor().unwrap(), 0.5), "Y: the cursor to the first of them");
}

fn a_barline_dragged() {
    let s = edit(scale());
    let h = s.heads();
    let y = h[..4].iter().map(|h| h.1).sum::<f64>() / 4.0;
    let end = |s: &Session| { let x = s.heads()[3].0; s.barlines().into_iter().find(|&b| b > x).unwrap() };
    let bl = end(&s);
    let live = s.drag_with((bl + 1.0, y), (bl + 28.0, y), LMB, |s| barlines(&s.score_ops()));
    assert!(live.iter().any(|x| (x - bl - 28.0).abs() <= 3.0) && !live.contains(&bl), "laid out as it goes, under the mouse: {bl} {live:?}");
    // (on the pages: bar 1 wider by the room bar 2 gives, barline_drag.rs)
    let kept = s.data("bar_room");
    let room: Vec<f64> = kept.split(';').filter_map(|e| e.split_once(':')?.1.parse().ok()).collect();
    assert!(kept.starts_with("0:") && room.len() == 2 && room[0] > 1.0 && near(room[0], -room[1]), "bar 1 wider, bar 2 as much narrower: {kept}");
    assert_eq!(s.undo().last().map(String::as_str), Some("move barline"));
    let menu = s.menu_text((end(&s) + 1.0, y));
    for item in ["Time signature at bar 2", "Key signature at bar 2", "Clef change before bar 2"] { assert!(menu.contains(item), "{item} in {menu}") }
}

fn signatures_deleted() {
    // (two sharps and 3/4 from bar 2)
    let s = edit(scale().markers(&[mk(0.0, 120.0, 4, 4), mk(2.0, 120.0, 3, 4)]).data("keys", "1:2"));
    let click = |g: &str, name: &str| {
        let (o, m) = (s.glyphs_of(g).remove(0), score_core::glyphs::glyph(name));
        s.click((o.x + (m.x0 + m.x1) / 2.0 * o.size / 4.0, o.base() - (m.y0 + m.y1) / 2.0 * o.size / 4.0));
        s.keys(&[DELETE]);
    };
    let three = "\u{e083}";
    assert_eq!((s.glyphs_of(glyph::SHARP).len(), s.glyphs_of(three).len()), (2, 1));
    click(glyph::SHARP, "sharp");
    assert_eq!((s.data("keys").as_str(), s.glyphs_of(glyph::SHARP).len()), ("", 0), "the first bar's key goes on");
    click(three, "time3");
    assert_eq!(s.glyphs_of(three).len(), 0);
    assert!((0..s.h.tempo_count().unwrap()).all(|i| s.h.tempo_marker(i).unwrap().num != 3));
}

fn a_trill_line() {
    let s = edit(scale());
    s.pick_to(0, 2);
    s.note_menu(0, "Ornament>Trill with a line (over the selected notes)");
    // (its notes, played: tick, pitch)
    let made = || s.clip_data(0, 0, "ornnotes").split_whitespace().map(|g| { let v: Vec<i64> = g.split(':').take(2).map(|v| v.parse().unwrap()).collect(); (v[0] / Q, v[1]) }).collect::<Vec<_>>();
    let beats = |v: &[(i64, i64)]| { let mut b: Vec<i64> = v.iter().map(|g| g.0).collect(); b.sort(); b.dedup(); b };
    let (kept, m) = (s.clip_data(0, 0, "ornament"), made());
    let top = |b: i64| m.iter().filter(|g| g.0 == b).map(|g| g.1).max();
    assert!(kept.starts_with("0:tl:2:") && kept.contains(":2880:"), "to their end: {kept}");
    assert_eq!((beats(&m), top(0), top(2)), (vec![0, 1, 2], Some(74), Some(77)), "each to its own upper neighbour");
    let dots = |s: &Session| s.score_ops().iter().filter(|o| o.is(Kind::Rect) && (1.0..=3.0).contains(&o.w) && (1.0..=3.0).contains(&o.h)).count();
    let (tr, all) = (s.glyphs_of(glyph::TRILL), dots(&s));
    assert!(tr.len() == 1 && all >= 5, "tr and a dotted line: {} {all}", tr.len());
    s.click((tr[0].x + 4.0, tr[0].base() - 4.0));
    let hd = s.ops().into_iter().find(|o| o.is(Kind::Circle) && o.colour() == [1.0; 3] && o.y > 94.0 && o.x > 90.0).expect("the handle at its end");
    let during = s.drag_with((hd.x, hd.y), (s.heads()[2].0 - 14.0, hd.y), LMB, dots);
    assert!(during > 0 && during < all, "shorter as it's dragged: {during} of {all}");
    assert!(s.clip_data(0, 0, "ornament").contains(":1920:"), "{}", s.clip_data(0, 0, "ornament"));
    assert_eq!((beats(&made()), s.midi_at(1920)), (vec![0, 1], vec![(960, 76)]), "note 3 as written");
}

fn a_note_dragged() {
    let s = edit(scale());
    let (at, sp) = (s.heads()[2], s.space());
    let (heads, texts) = s.drag_with(at, (at.0 + 1.0, at.1 - sp), LMB, |s| {
        let ops = s.ops();
        (ops.iter().filter(|o| o.is_head() && o.x > 90.0).map(|o| (o.center(), o.c[3])).collect::<Vec<_>>(), ops.into_iter().filter(|o| o.is(Kind::Text)).map(|o| o.s).collect::<Vec<_>>())
    });
    let by = |y: f64| heads.iter().filter(|h| (h.0 .0 - at.0).abs() < 4.0 && (h.0 .1 - y).abs() < 2.5).count();
    assert_eq!((by(at.1 - sp), by(at.1)), (1, 0), "shown moved as it goes, nothing where it was");
    assert!(heads.iter().all(|h| (h.1 - 0.55).abs() > 1e-6), "no ghost");
    assert!(texts.iter().any(|t| t == "G5"), "its new pitch said");
    assert_eq!((s.midi_at(1920), s.undo().last().map(String::as_str)), (vec![(960, 79)], Some("move notes")));
}

fn a_rubber_band() {
    let s = edit(scale());
    let h = s.heads();
    s.drag((h[4].0 - 8.0, h[4].1 - 40.0), (h[6].0 + 8.0, h[4].1 + 40.0));
    assert_eq!(s.selected(0), [3840, 4800, 5760]);
}

fn alt_drag_pans() {
    let s = edit(scale().size(380.0, 560.0));
    s.pick(1);
    let was = s.win(|w| w.view);
    s.drag_with((316.0, 300.0), (166.0, 300.0), LMB | ALT, |_| ());
    let now = s.win(|w| w.view);
    assert_eq!(s.selected(0), [960], "the selection as it was");
    assert!(near(now[0] - was[0], 150.0), "150 px along: {was:?} {now:?}");
}

fn note_input_by_the_mouse() {
    let s = edit(project(vec![track("Flute", vec![item(0.0, 8.0, &quarters(0, &[72, 74]))]), track("Oboe", vec![])]));
    let name: Vec<Op> = s.texts().into_iter().filter(|o| o.s == "Oboe").collect();
    assert_eq!(name.len(), 1, "a track without notes: a staff");
    let (y, x) = (s.staff_tops()[1] + 2.0 * s.space(), s.heads()[0].0);
    s.click((x, y));
    s.click((x, y));
    assert_eq!((s.clips(1).len(), &s.st()["input"]), (0, &json!(false)), "a double click: nothing");
    s.typed("n");
    s.click((x, y));
    assert_eq!(s.played(1).iter().map(|n| (n.0, n.2)).collect::<Vec<_>>(), [(0, 71)], "N, then a click: a note, in a new item");
    // the note a click would add, shown under the mouse
    let ghost = |at: P| { s.win(|w| (w.mx, w.my) = at); s.idle(2); s.ops().into_iter().filter(|o| o.is_music() && (o.c[3] - 0.75).abs() < 1e-6).collect::<Vec<_>>() };
    let up = y - s.space();
    let g = ghost((x + 60.0, up));
    assert!(g.len() == 1 && s.texts().iter().any(|o| o.s == "D5"), "{g:?}");
    s.typed(".");
    let g = ghost((x + 61.0, up));
    let (dots, heads): (Vec<&Op>, Vec<&Op>) = g.iter().partition(|o| o.s == glyph::DOT);
    assert!(dots.len() == 1 && heads.len() == 1 && dots[0].x > heads[0].x && dots[0].base() < heads[0].base(), "dotted: its dot in the space above: {g:?}");
    s.typed(".");
    let g = ghost((x + 62.0, up));
    assert_eq!(g.iter().filter(|o| o.s == glyph::DOT).count(), 2);
    s.typed(".");
    s.keys(&[ESC]);
    s.pick(0);
    s.typed("e");
    assert!(s.played(0).iter().any(|n| (n.0, n.2) == (960, 76)), "a letter after a note selected: added");
}

fn the_palette_s_values() {
    let s = edit(scale());
    let middle = s.staff_tops()[0] + 2.0 * s.space();
    let new = |s: &Session| s.played(0).into_iter().filter(|n| n.0 >= 7680).collect::<Vec<_>>();
    s.palette(1, 2, 2);
    s.click((s.bar_point_at(3, 0.7, 1, 2.0).0, middle));
    let v = new(&s);
    assert!(v.len() == 1 && (v[0].1 - v[0].0, v[0].2) == (480, 71), "an 8th on the middle line: {v:?}");
    s.palette(2, 1, 1);
    assert_eq!(new(&s).iter().map(|n| n.2).collect::<Vec<_>>(), [72], "its sharp");
    s.palette(1, 2, 2);
    let before = s.notes().len();
    s.click(s.bar_point_at(4, 0.7, 1, 2.0));
    assert_eq!(s.notes().len(), before + 1, "the value again: note input still on");
    drop(s);
    let s = edit(scale());
    s.pick(1);
    s.palette(1, 3, 1);
    let v = s.played(0);
    assert!(v.len() == 8 && v[1] == (960, 1200, 74) && v[2] == (1920, 2880, 76), "a note selected: its value: {v:?}");
    drop(s);
    let s = edit(scale());
    s.palette(1, 2, 2);
    s.palette(1, 5, 2);
    let at = s.bar_point_at(3, 0.7, 1, 2.0);
    for k in 0..3 { s.click((at.0 + k as f64 * 0.1, at.1)) }
    let v = new(&s);
    assert!(!v.is_empty() && v.iter().all(|n| n.1 - n.0 == 320), "triplet 8ths: {v:?}");
}

fn a_marking_hidden() {
    let grey = [0.62; 3];
    let dyns = |s: &Session| s.score_ops().into_iter().filter(|o| o.is(Kind::Text) && o.face == "Leland Text").collect::<Vec<_>>();
    let s = edit(scale());
    s.pick(2);
    s.palette(3, 3, 2);
    let f = s.mark_center(&s.marks_of("dyn")[0]);
    s.menu(f, "Hide");
    assert!(dyns(&s)[0].coloured(grey), "greyed out");
    assert_eq!(s.lane(0, 11).iter().map(|c| c.1).collect::<Vec<_>>(), [96], "still in force");
    assert!(s.data("hidden_marks").contains("dyn|f|"), "{}", s.data("hidden_marks"));
    s.click(f);
    s.keys_with(&[8], CTRL | SHIFT);
    assert!(dyns(&s)[0].coloured([0.0; 3]), "Ctrl+Shift+H: shown again");
    drop(s);
    // every marking of a kind: Filter
    let s = edit(scale());
    s.pick(2);
    s.palette(3, 3, 2);
    s.pick(5);
    s.palette(3, 2, 1);
    s.keys(&[ESC]);
    s.tab_menu("filter", "Dynamics");
    s.keys_with(&[8], CTRL | SHIFT);
    assert!(dyns(&s).len() == 2 && dyns(&s).iter().all(|o| o.coloured(grey)) && s.lane(0, 11).len() == 2, "nothing selected: the score's");
    s.click(s.between(4, 5));
    s.tab_menu("filter", "Dynamics");
    s.keys(&[DELETE]);
    assert_eq!((s.lane(0, 11).iter().map(|c| c.0).collect::<Vec<_>>(), s.undo().last().map(String::as_str)), (vec![1919], Some("delete 1 markings")), "bar 2's alone");
}

fn all_selected_and_a_bar_gone_to() {
    let s = edit(scale());
    s.keys_with(&[CTRL_A], CTRL);
    assert_eq!(s.selected(0).len(), 8);
    s.type_in("2");
    s.keys_with(&[7], CTRL);
    assert!(near(s.h.edit_cursor().unwrap(), 2.0), "Ctrl+G 2");
}
}

#[test]
fn the_transport_s_buttons() {
    let _one = alone();
    let s = Session::new(scale());
    s.idle(2);
    s.win(|w| w.commands.clear());
    for b in ["t_start", "t_play", "t_pause", "t_stop", "t_end"] { s.click(s.button(b).unwrap_or_else(|| panic!("no {b}"))) }
    assert_eq!(s.win(|w| w.commands.clone()), [40042, 1007, 1008, 1016, 40043]);
}

#[test]
fn playing_with_a_bar_selected() {
    let _one = alone();
    let s = Session::new(project(vec![track("Cello", vec![]), scale().tracks.remove(0)]));
    s.idle(2);
    let solo = || [0, 1].map(|t| s.h.track_value(s.track(t), "I_SOLO").unwrap_or(0.0));
    let h: Vec<P> = s.heads();
    s.click(((h[0].0 + h[1].0) / 2.0, h[0].1));
    s.h.play();
    s.idle(2);
    assert_eq!(solo(), [0.0, 2.0], "its instrument alone");
    // edited meanwhile: no undo step has the solo in it
    s.keys(&[UP]);
    s.keys(&[UP]);
    assert_eq!(solo(), [0.0, 2.0]);
    s.h.stop();
    s.idle(2);
    assert_eq!(solo(), [0.0, 0.0], "stopped: as before");
    assert!(s.h.undo());
    s.idle(2);
    assert_eq!((solo(), s.pitches(1)[0]), ([0.0, 0.0], 74), "undone: not soloed again, one step back");
}
