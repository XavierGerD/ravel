//! Tuplets, stems and beams, a transposing instrument, grace notes, ornaments.
use crate::common;
use common::draw::{glyph, Kind};
use common::edit::*;
use common::*;

/// (start, length) from bar 3 on
fn from_bar_3(s: &Session) -> Vec<(i64, i64)> { s.played(0).iter().filter(|n| n.0 >= 7680).map(|n| (n.0, n.1 - n.0)).collect() }
/// note input after the last note: letters typed, then the last n heads selected with the rubber band
fn typed_in(value: &str, letters: &str) -> Session {
    let s = edit(scale());
    s.pick(7);
    s.typed(&format!("n{value}{letters}"));
    s.keys(&[ESC]);
    let (h, n) = (s.heads(), letters.len());
    let first = h[h.len() - n];
    s.drag((first.0 - 8.0, first.1 - 60.0), (h[h.len() - 1].0 + 8.0, first.1 + 60.0));
    s
}
/// what plays from a tick to another: (start, length, pitch)
fn run(s: &Session, a: i64, b: i64) -> Vec<(i64, i64, i32)> { s.played(0).iter().filter(|n| n.0 >= a && n.0 < b).map(|n| (n.0, n.1 - n.0, n.2)).collect() }

both! {
fn a_tuplet_from_the_note_entered() {
    let s = edit(scale());
    s.pick(7);
    s.typed("n4c");
    s.typed_with("5", CTRL);
    s.typed("d");
    s.keys(&[ESC]);
    assert_eq!(from_bar_3(&s), [(7680, 384), (9600, 480)], "Ctrl+5: the 8th a quintuplet's first, two beats of it; the next a plain 8th after it");
    assert!(s.italics().contains(&"5".into()));
    drop(s);
    let s = edit(scale());
    s.pick(1);
    s.typed_with("3", CTRL);
    assert_eq!(run(&s, 960, 3840).iter().map(|n| (n.0, n.1)).collect::<Vec<_>>(), [(960, 640), (2880, 960)], "a clicked quarter: a triplet's, the rest of it rests");
}

fn notes_made_a_tuplet() {
    let s = typed_in("4", "cdefg");
    s.typed_with("5", CTRL);
    assert_eq!(from_bar_3(&s), [0, 1, 2, 3, 4].map(|i| (7680 + 384 * i, 384)), "five 8ths: over two beats");
    assert_eq!(s.last_undo(), "tuplet");
    s.pick(s.heads().len() - 4);
    s.typed_with("3", ALT);
    assert_eq!(from_bar_3(&s), [(7680, 384), (8064, 192), (8448, 384), (8832, 384), (9216, 384)], "one of them a 16th: the quintuplet's");
    assert_eq!(s.italics(), ["5"], "one quintuplet still");
    drop(s);
    let s = typed_in("3", "cdefgab");
    s.typed_with("7", CTRL);
    assert_eq!(from_bar_3(&s).iter().map(|n| n.0).collect::<Vec<_>>(), (0..7).map(|k| 7680 + (k as f64 * 960.0 / 7.0).round() as i64).collect::<Vec<_>>(), "seven 16ths: a beat's sevenths");
    assert!(s.italics().contains(&"7".into()));
}

fn a_stem_flipped() {
    let eighths = || { let mut v = line(&[67, 68, 69, 70, 71, 72, 73, 74], Q / 2); v.push(n(4 * Q, 5 * Q, 72)); edit(flute(8.0, &v)) };
    let s = eighths();
    // (as drawn: the stem by the head, over it or under)
    let up = |s: &Session| { let h = *s.heads().last().unwrap(); let st = s.score_ops().into_iter().find(|o| o.is(Kind::Rect) && o.h > 15.0 && o.w <= 2.0 && (o.x - h.0).abs() <= 8.0).expect("its stem"); st.y + st.h <= h.1 + 4.0 };
    assert!(!up(&s));
    s.pick(8);
    s.typed("x");
    assert!(up(&s) && s.clip_data(0, 0, "notation").contains(":u"), "kept with the take: {}", s.clip_data(0, 0, "notation"));
    drop(s);
    // beams joined, broken
    let s = eighths();
    let plain = s.beams();
    let after = |i: usize, what: &str| { s.note_menu(i, what); s.beams() };
    assert!(plain >= 2);
    assert_eq!([after(2, "Beam>Join"), after(2, "Beam>Automatic"), after(1, "Beam>Break")], [plain - 1, plain, plain - 1]);
}

fn beams_over_rests() {
    let s = edit(flute(8.0, &[n(0, Q / 2, 72), n(Q, 3 * Q / 2, 74), n(3 * Q / 2, 2 * Q, 76)]));
    // (a beam's width: the slanted ones' corners, the level ones')
    let wide = || {
        let x: Vec<f64> = s.score_ops().iter().flat_map(|o| match o.kind { Kind::Tri if o.pts.len() == 8 => vec![o.pts[0], o.pts[2]], Kind::Rect if (3.0..=6.0).contains(&o.h) && o.w > 8.0 => vec![o.x, o.x + o.w], _ => vec![] }).collect();
        if x.is_empty() { 0.0 } else { x.iter().copied().fold(f64::MIN, f64::max) - x.iter().copied().fold(f64::MAX, f64::min) }
    };
    let press = |row: usize, col: usize| { s.pick_to(0, 2); s.palette(4, row, col); (s.flags(), wide()) };
    let was = (s.flags(), wide());
    let over = press(2, 1);
    assert_eq!((was.0, over.0), (1, 0), "over the rest: no flag");
    assert!(over.1 > was.1 + 10.0, "a longer beam: {was:?} {over:?}");
    assert_eq!((press(2, 2).0, press(3, 1).0), (3, 1), "flags; automatic");
}

fn a_transposed_score() {
    // (a clarinet in Bb: written a major second up)
    let s = edit(project(vec![track("Clarinet in Bb", vec![item(0.0, 8.0, &[n(0, Q, 72)])]), track("Flute", vec![item(0.0, 8.0, &quarters(0, &[72, 74, 76]))])]));
    let concert = s.heads()[0];
    s.tab_menu("score", "Transposed score");
    s.idle(2);
    let written = s.heads()[0];
    assert_eq!(s.data("written"), "1");
    let sharps = s.score_ops().iter().filter(|o| o.is_music() && o.s == glyph::SHARP && o.x < written.0 - 20.0 && (o.base() - written.1).abs() < 60.0).count();
    assert!((concert.1 - written.1 - 4.5).abs() < 0.6 && sharps == 2, "a step up, in D: {concert:?} {written:?} {sharps}");
    s.click(written);
    s.palette(2, 1, 1);
    assert_eq!(s.played(0), [(0, 960, 73)], "a sharp on the written D: C sharp sounds");
    s.typed("ne");
    s.keys(&[ESC]);
    assert!(run(&s, 960, 961).iter().any(|n| n.2 == 74), "E typed: D sounds: {:?}", s.played(0));
}

fn grace_notes() {
    let s = edit(scale());
    s.pick(1);
    s.typed("/");
    assert_eq!((run(&s, 1, 961), s.clip_data(0, 0, "grace")), (vec![(840, 120, 76), (960, 960, 74)], "840:a".into()), "a step above, a 32nd before");
    let mut heads: Vec<_> = s.score_ops().into_iter().filter(|o| o.is_head()).collect();
    heads.sort_by(|a, b| a.size.total_cmp(&b.size));
    assert!(heads.len() == 9 && heads[0].size < heads[1].size * 0.8 && heads[1].size == heads[8].size, "drawn small, the rhythm as it was");
    s.click((heads[0].x + 2.0, heads[0].base()));
    s.keys(&[UP]);
    assert_eq!(run(&s, 1, 960), [(840, 120, 77)]);
    drop(s);
    let s = edit(scale());
    s.pick(7);
    s.typed("n/ab");
    s.keys(&[ESC]);
    assert_eq!(run(&s, 7000, 99999), [(7560, 120, 81), (7680, 960, 83)], "in note input: before the caret, then on it");
}

fn ornaments() {
    let s = edit(scale());
    s.note_menu(1, "Ornament>Trill");
    let m = run(&s, 960, 1920);
    assert_eq!((m[0], m.iter().take(4).map(|n| n.2).collect::<Vec<_>>(), m.last().map(|n| n.0 + n.1)), ((960, 120, 74), vec![74, 76, 74, 76], Some(1920)));
    let tr = s.glyphs_of(glyph::TRILL);
    assert_eq!((s.heads().len(), tr.len()), (8, 1), "the score as it was");
    assert!(!s.glyphs_of(&char_of("wiggleTrill")).is_empty());
    s.click((tr[0].x + 3.0, tr[0].base() - 4.0));
    s.keys(&[DELETE]);
    assert_eq!(run(&s, 960, 1920), [(960, 960, 74)], "deleted: its notes gone");
    s.note_menu(1, "Ornament>Mordent (upper)");
    assert_eq!(run(&s, 960, 1920), [(960, 120, 74), (1080, 120, 76), (1200, 720, 74)]);
    drop(s);
    let s = edit(flute(8.0, &[n(0, Q, 60), n(0, Q, 64), n(0, Q, 67), n(Q, 2 * Q, 72), n(2 * Q, 3 * Q, 76)]));
    s.note_menu(0, "Ornament>Arpeggio");
    let mut m = run(&s, 0, 960);
    m.sort_by_key(|n| n.2);
    assert!(m.len() == 3 && m[0].0 == 0 && m[1].0 > 0 && m[1].0 < m[2].0 && m[2].0 <= 120 && m.iter().all(|n| n.0 + n.1 == 960), "from the bottom, their ends as written: {m:?}");
    s.note_menu(3, "Ornament>Glissando");
    let m = run(&s, 960, 1920);
    assert_eq!((m.iter().map(|n| n.2).collect::<Vec<_>>(), m[0].1), (vec![72, 73, 74, 75], 480), "half its value, then up to the next");
}

fn a_note_s_own_value_shown() {
    // (6/8: a quarter on the second 8th, a dotted quarter over the beat: one head each, untied)
    let s = edit(flute(6.0, &[n(0, 480, 72), n(480, 1440, 74), n(1440, 2400, 76), n(2400, 2880, 77), n(2880, 3360, 79), n(3360, 4800, 81), n(4800, 5760, 72)]).markers(&[mk(0.0, 120.0, 6, 8)]));
    let mut v: Vec<(i64, i64, i64, i64)> = s.find(json!({})).iter().map(|h| (num(&h["ev"]["tick"]) as i64, num(&h["note"]["pitch"]) as i64, num(&h["ev"]["dur"]) as i64, h["ev"]["dots"].as_f64().unwrap_or(0.0) as i64)).collect();
    v.sort();
    assert_eq!(v, [(0, 72, 480, 0), (480, 74, 960, 0), (1440, 76, 960, 0), (2400, 77, 480, 0), (2880, 79, 480, 0), (3360, 81, 1440, 1), (4800, 72, 960, 0)]);
}

fn the_bar_s_menus_by_key() {
    let s = edit(scale());
    let menu = |k: &str| { s.typed(k); s.win(|w| w.last_menu.clone()) };
    let t = menu("t");
    assert!(t.contains("4/4") && t.contains("3/4"), "{t}");
    s.pick(1);
    let k = menu("k");
    assert!(k.contains("G major / E minor"), "{k}");
    s.pick(1);
    let q = menu("q");
    assert!(q.contains("Bass") && q.contains("Treble"), "{q}");
    s.key_menu('t' as i64, "3/4");
    assert!((0..s.h.tempo_count().unwrap()).any(|i| s.h.tempo_marker(i).unwrap().num == 3), "T, 3/4: the cursor's bar");
}
}
