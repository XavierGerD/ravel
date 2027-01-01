//! Ties and the pieces of a tied note, clef changes and 8va lines going with the music.
use crate::common;
use common::edit::*;
use common::*;

fn of(s: &Session, p: i32) -> Vec<(i64, i64)> { s.played(0).iter().filter(|n| n.2 == p).map(|n| (n.0, n.1)).collect() }
/// the heads from the left, chords' from the top
fn across(s: &Session) -> Vec<P> { let mut h = s.heads(); h.sort_by(|a, b| a.0.total_cmp(&b.0)); h }

both! {
fn ties_go_forward() {
    // (C5 on beats 3, 4 | 1, 2)
    let s = edit(flute(8.0, &quarters(0, &[74, 76, 72, 72, 72, 72, 83, 84])));
    let enter = |i: usize| { s.click(across(&s)[i]); s.keys(&[ENTER]); of(&s, 72) };
    assert_eq!((enter(2), s.heads().len()), (vec![(1920, 3840), (3840, 4800), (4800, 5760)], 8), "one note, both heads drawn");
    assert_eq!(enter(3), [(1920, 4800), (4800, 5760)], "its last head: on, over the barline");
    assert_eq!(enter(4), [(1920, 5760)]);
    assert_eq!(enter(3), [(1920, 3840), (3840, 5760)], "a head tied on: untied there");
    assert_eq!(enter(2), [(1920, 2880), (2880, 3840), (3840, 5760)]);
}

fn a_tie_and_what_follows() {
    let s = edit(flute(16.0, &[n(2 * Q, 3 * Q, 74), n(3 * Q, 4 * Q, 72), n(4 * Q, 5 * Q, 72), n(5 * Q, 6 * Q, 76), n(7 * Q, 8 * Q, 79)]));
    s.pick(1);
    s.keys(&[ENTER]);
    assert_eq!(of(&s, 72), [(2880, 4800)]);
    s.keys(&[ENTER]);
    assert_eq!(of(&s, 72), [(2880, 3840), (3840, 4800)], "still selected: untied");
    s.pick(s.heads().len() - 1);
    s.keys(&[ENTER]);
    assert_eq!(of(&s, 79), [(6720, 8640)], "nothing after it: held for its value again");
    s.pick(0);
    s.keys(&[ENTER]);
    assert_eq!(of(&s, 74), [(1920, 2880)], "another pitch right after: no tie");
    assert!(["tie", "untie"].iter().all(|u| s.undo().iter().any(|v| v == u)), "{:?}", s.undo());
}

fn one_note_of_a_chord_tied() {
    let s = edit(flute(8.0, &[n(0, Q, 72), n(0, Q, 76), n(Q, 2 * Q, 72), n(Q, 2 * Q, 76)]));
    let plain = s.shapes().len();
    s.pick(0);
    s.keys(&[ENTER]);
    assert_eq!((s.played(0), s.heads().len()), (vec![(0, 960, 72), (0, 1920, 76), (960, 1920, 72)], 4));
    assert!(s.shapes().len() > plain, "its tie drawn");
    s.pick(0);
    s.keys(&[ENTER]);
    assert_eq!((s.played(0), s.shapes().len()), (vec![(0, 960, 72), (0, 960, 76), (960, 1920, 72), (960, 1920, 76)], plain));
}

fn a_tie_into_a_chord() {
    // (the chord's G5 a few ticks late, as it was played; or the chord at the start of the next item)
    let g5 = |s: &Session| {
        let mut v: Vec<(i64, i64)> = s.clips(0).iter().flat_map(|&c| { let at = (s.h.clip_qn(c, 0.0).unwrap() * Q as f64).round() as i64; s.h.notes(c).into_iter().filter(|n| n.pitch == 79).map(move |n| (at + n.start as i64, at + n.end as i64)) }).collect();
        v.sort();
        v
    };
    let first = [n(0, 960, 72), n(960, 1920, 74), n(1920, 2880, 76), n(2880, 3840, 79)];
    let chord = |at: i64, late: i64| [n(at + late, at + 960, 79), n(at, at + 960, 76), n(at, at + 960, 84), n(at + 960, at + 1920, 86)];
    let whole = [&first[..], &chord(3840, 6)].concat();
    for items in [vec![item(0.0, 8.0, &whole)], vec![item(0.0, 2.0, &first), item(2.0, 6.0, &chord(0, 0))]] {
        let split = items.len() == 2;
        let s = edit(project(vec![track("Flute", items)]));
        let plain = s.shapes().len();
        s.pick(3);
        s.keys(&[ENTER]);
        assert_eq!((g5(&s), s.heads().len()), (vec![(2880, 4800)], 8), "one held into the chord, whose three heads stay");
        assert!(s.shapes().len() > plain);
        if split { assert_eq!(s.h.items(s.track(0)).unwrap()[0].len, 2.5, "its item made longer for it") }
    }
}

fn a_piece_of_a_tied_note() {
    // (F5 on beat 4 over the barline to a quarter)
    let tied = || edit(flute(8.0, &[n(0, Q, 72), n(Q, 2 * Q, 74), n(2 * Q, 3 * Q, 76), n(3 * Q, 5 * Q, 77), n(5 * Q, 6 * Q, 79)]));
    let s = tied();
    let h = s.heads();
    assert_eq!(h.len(), 6);
    s.click(h[4]);
    let lit = s.heads_lit();
    assert!(lit.len() == 1 && (lit[0].0 - h[4].0).abs() < 8.0, "its second head: that piece alone");
    s.typed_with("4", ALT);
    assert_eq!((of(&s, 77), s.heads_lit().len()), (vec![(2880, 4320)], 1), "an eighth");
    s.pick(3);
    s.typed_with("4", ALT);
    assert_eq!(of(&s, 77), [(2880, 3360), (3840, 4320)], "the first piece an eighth: a rest, the other where it was");
    assert_eq!(s.layered(0).into_iter().filter(|n| n.2 == 77).collect::<Vec<_>>(), [(2880, 480, 77, false), (3840, 480, 77, false)], "written so too");
    drop(s);
    let s = tied();
    s.pick(4);
    s.keys(&[DELETE]);
    assert_eq!((of(&s, 77), s.notes().len()), (vec![(2880, 3840)], 5), "the second piece deleted");
    drop(s);
    let s = tied();
    s.pick(3);
    s.keys(&[DELETE]);
    assert_eq!(of(&s, 77), [(3840, 4800)], "the first");
    drop(s);
    let s = tied();
    s.pick_to(0, 3);
    assert_eq!(s.heads_lit().len(), 5, "Shift+click: the tied note whole");
    s.click(h[4]);
    s.click(h[0]);
    assert_eq!(s.heads_lit().len(), 1);
}

fn a_tie_picked_and_flipped() {
    // (F5 on beat 4 over the barline to a quarter: its tie between heads 3 and 4)
    let s = edit(flute(8.0, &[n(0, Q, 72), n(Q, 2 * Q, 74), n(2 * Q, 3 * Q, 76), n(3 * Q, 5 * Q, 77), n(5 * Q, 6 * Q, 79)]));
    let h = s.heads();
    // (the tie's band: its points between the two heads, where they are from the heads)
    let band = |s: &Session| -> Vec<(f64, f64)> {
        s.shapes().iter().flat_map(|o| o.pts.chunks_exact(2).map(|p| (p[0], p[1])).collect::<Vec<_>>())
            .filter(|p| p.0 > h[3].0 + 2.0 && p.0 < h[4].0 - 2.0).collect()
    };
    let side = |s: &Session| { let b = band(s); (b.iter().map(|p| p.1).sum::<f64>() / b.len() as f64 - h[3].1).signum() };
    let on_tie = |s: &Session| { let b = band(s); let mid = (h[3].0 + h[4].0) / 2.0; (mid, b.iter().min_by(|a, c| (a.0 - mid).abs().total_cmp(&(c.0 - mid).abs())).unwrap().1) };
    let was = side(&s);
    assert!(!band(&s).is_empty() && was != 0.0, "a tie drawn");
    s.click(on_tie(&s));
    assert_eq!((s.picked().as_str(), s.heads_lit().len()), ("tie", 0), "the tie picked, not a note");
    s.typed("x");
    assert_eq!((side(&s), s.track_data(0, "marks_dy").as_str(), s.last_undo().as_str()), (-was, "tie:2880:77.1=1;", "flip tie"));
    assert_eq!(s.picked(), "tie", "still selected, on its other side");
    assert!(s.menu_text(on_tie(&s)).contains("Flip"));
    s.menu(on_tie(&s), "Flip");
    assert_eq!((side(&s), s.track_data(0, "marks_dy").as_str()), (was, ""), "back to its own side");
    // (not dragged, nor deleted: Delete leaves it, Enter on its note unties it)
    s.drag(on_tie(&s), (on_tie(&s).0, on_tie(&s).1 - 3.0 * s.space()));
    s.keys(&[DELETE]);
    assert_eq!((side(&s), of(&s, 77)), (was, vec![(2880, 4800)]));
    s.click(h[3]);
    assert_eq!((s.picked().as_str(), s.heads_lit().len()), ("", 1), "its note still picked on its head");
}

// ---- clef changes, 8va lines ----

fn clefs_copied() {
    let s = edit({ let mut p = scale(); p.tracks[0].items[0].len = 10.0; p.tracks[0] = p.tracks[0].clone().data("clefs", "4:bass;8:treble"); p });
    let kept = |s: &Session| s.clefs(0).iter().map(|c| format!("{}:{}", c.0 / Q, c.1)).collect::<Vec<_>>().join(";");
    assert_eq!(kept(&s), "4:bass;8:treble");
    s.click(s.bar_point_at(2, 0.98, 1, 2.0));
    assert_eq!(s.boxes().len(), 1);
    s.keys(&[COPY]);
    s.click(s.bar_point(4));
    s.keys(&[PASTE]);
    assert_eq!(kept(&s), "4:bass;8:treble;12:bass;16:treble", "bar 2 into bar 4: bass there, treble again after it");
    s.keys(&[ESC]);
    s.click(s.bar_point_at(2, 0.98, 1, 2.0));
    s.typed("r");
    assert_eq!(kept(&s), "4:bass;8:bass;12:bass;16:treble", "repeated: bar 3 too");
}

fn clefs_and_8vas_go_with_the_music() {
    let s = edit(scale());
    s.note_menu(4, "Clef from here>Bass");
    s.pick_to(4, 5);
    s.note_menu(4, "8va (written an octave lower)");
    assert_eq!((s.clefs(0), s.ottavas(0)), (vec![(3840, "bass".into())], vec![(3840, 5760, 1)]));
    s.move_items(0, 4.0);
    assert_eq!((s.clefs(0), s.ottavas(0)), (vec![(7680, "bass".into())], vec![(7680, 9600, 1)]), "its item a bar later");
    let drawn: Vec<i64> = list(&s.layout()["staves"][0]["clef_changes"]).iter().map(|c| num(&c["tick"]) as i64).collect();
    assert_eq!(drawn, [7680], "drawn there");
    drop(s);
    let s = edit(scale());
    s.pick_to(0, 3);
    s.note_menu(0, "8va (written an octave lower)");
    s.keys(&[ESC]);
    s.click(s.between(1, 2));
    s.typed("r");
    assert_eq!(s.ottavas(0), [(0, 3840, 1), (3840, 7680, 1)], "a bar under an 8va repeated");
}

fn the_last_bar_s_clef_and_8va_repeated() {
    // (its item is made longer for the repeat: they're kept in it)
    let s = edit({ let mut p = scale(); p.tracks[0].items[0].len = 4.0; p });
    s.note_menu(5, "Clef from here>Bass");
    s.pick_to(4, 5);
    s.note_menu(4, "8va (written an octave lower)");
    s.keys(&[ESC]);
    s.click(s.bar_point_at(2, 0.98, 1, 2.0));
    assert_eq!(s.boxes().len(), 1);
    s.typed("r");
    let bass = |at: &[i64]| at.iter().map(|&q| (q * Q, "bass".to_string())).collect::<Vec<_>>();
    assert_eq!((s.clefs(0), s.ottavas(0)), (bass(&[5, 9]), vec![(4 * Q, 6 * Q, 1), (8 * Q, 10 * Q, 1)]));
    s.move_items(0, 4.0);
    assert_eq!((s.clefs(0), s.ottavas(0)), (bass(&[9, 13]), vec![(8 * Q, 10 * Q, 1), (12 * Q, 14 * Q, 1)]), "moved: both go along");
}

fn a_clef_at_a_note_across() {
    let s = edit(project(vec![track("Piano", vec![]),
        track("R.H.", vec![item(0.0, 8.0, &[n(0, 240, 55), n(240, 480, 60), n(480, 720, 64), n(720, 960, 67), n(960, 3840, 72)]).data("cross", "240:1 480:1")]).within(0),
        track("L.H.", vec![item(0.0, 8.0, &[n(960, 3840, 48)])]).within(0)]));
    s.click(across(&s)[1]);
    s.menu(across(&s)[1], "Clef from here>Treble");
    assert_eq!((s.clefs(2), s.clefs(1)), (vec![(240, "treble".into())], vec![]), "a right hand's note on the left one's staff: that staff's clef");
    // moved to the next note drawn on that staff, the crossed one, then its own; and back
    let g = s.glyphs_of(common::draw::glyph::CLEF_G).pop().unwrap();
    let m = score_core::glyphs::glyph("clefG");
    s.click((g.x + (m.x0 + m.x1) / 2.0 * g.size / 4.0, g.base() - (m.y0 + m.y1) / 2.0 * g.size / 4.0));
    let at = |k: i64| { s.keys(&[k]); s.clefs(2)[0].0 };
    assert_eq!([at(RIGHT), at(RIGHT), at(LEFT)], [480, 960, 480]);
}

fn pasted_at_a_rest() {
    let s = edit(flute(4.0, &quarters(0, &[72, 74, 76, 77, 79])));
    s.pick_to(0, 1);
    s.keys(&[COPY]);
    let r = s.glyphs_of(common::draw::glyph::REST_QUARTER);
    assert_eq!(r.len(), 1);
    s.click(r[0].center());
    s.keys(&[PASTE]);
    assert_eq!(s.played(0)[4..], [(3840, 4800, 79), (4800, 5760, 72), (5760, 6720, 74)], "from beat 2 of bar 2");
    assert_eq!(s.selected(0), [4800, 5760]);
}
}
