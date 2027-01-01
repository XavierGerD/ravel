//! Slurs clicked, reshaped, flipped, and what they do to how the notes play; the key; a rest deleted; bars made wider, put in.
use crate::common;
use common::draw::{colour, glyph, Kind, Op};
use common::edit::*;
use common::*;

/// a point on a slur's curve, half way between two heads
fn on_slur(s: &Session, a: usize, b: usize) -> P {
    let h = s.heads();
    let mid = (h[a].0 + h[b].0) / 2.0;
    let t = s.shapes().into_iter().filter(|o| o.pts[0].min(o.pts[2]) <= mid && mid <= o.pts[0].max(o.pts[2])).min_by(|a, b| a.pts[1].total_cmp(&b.pts[1])).expect("a slur there");
    (mid, (t.pts[1] + t.pts[3]) / 2.0)
}
fn slur(s: &Session, a: usize, b: usize) { s.pick_to(a, b); s.typed("s") }
fn off(s: &Session) { let h = s.heads()[0]; s.click((h.0, h.1 + 120.0)) }
fn is_sel(o: &Op) -> bool { o.coloured(colour("sel")) }
/// a selected slur's pins: its ends, its handles
fn pins(s: &Session) -> (Vec<P>, Vec<P>) {
    let ops: Vec<Op> = s.ops().into_iter().filter(|o| o.x > 90.0 && o.y > 94.0).collect();
    let mut hs: Vec<P> = ops.iter().filter(|o| o.is(Kind::Circle) && o.colour() == [1.0; 3]).map(|o| (o.x, o.y)).collect();
    let mut es: Vec<P> = ops.iter().filter(|o| o.is(Kind::Rect) && near(o.w, 9.0) && near(o.h, 9.0) && is_sel(o)).map(|o| (o.x + 4.5, o.y + 4.5)).collect();
    hs.sort_by(|a, b| a.0.total_cmp(&b.0));
    es.sort_by(|a, b| a.0.total_cmp(&b.0));
    (es, hs)
}
/// the selected slur's band as it's drawn over the score
fn band(ops: &[Op]) -> Vec<Vec<f64>> { let mut v: Vec<Vec<f64>> = ops.iter().filter(|o| o.is(Kind::Tri) && is_sel(o)).map(|o| o.pts.clone()).collect(); v.sort_by(|a, b| a[0].total_cmp(&b[0])); v }
fn ends(s: &Session) -> Vec<i64> { s.played(0).iter().map(|n| n.1).collect() }
fn as_written(s: &Session) -> Vec<(i64, i64, bool)> { s.layered(0).iter().map(|n| (n.0, n.1, n.3)).collect() }

both! {
fn a_slur_clicked() {
    let s = edit(scale());
    slur(&s, 0, 1);
    slur(&s, 2, 3);
    off(&s);
    s.click(s.between(0, 1));
    assert_eq!(s.boxes().len(), 1, "on the staff under it: the bar");
    off(&s);
    s.click(on_slur(&s, 0, 1));
    assert_eq!(s.picked(), "slur");
    assert!(band(&s.ops()).len() > 8, "drawn over in the selection's colour");
    s.keys(&[DELETE]);
    assert_eq!((s.slurs(0), s.last_undo().as_str()), (vec![(1901, 3839)], "remove slur"));
}

fn a_slur_reshaped() {
    let s = edit(scale());
    slur(&s, 0, 2);
    off(&s);
    s.click(on_slur(&s, 0, 2));
    let shape = || s.track_data(0, "slurs").split_once(':').map_or(String::new(), |x| x.1.to_string());
    let sp = s.space();
    let (e, h) = pins(&s);
    assert_eq!((e.len(), h.len()), (2, 2), "two ends, two handles");
    // thin at its ends
    let b = band(&s.ops());
    let w = |a: usize, c: usize, q: &Vec<f64>| (q[a] - q[c]).hypot(q[a + 1] - q[c + 1]);
    let widest = b.iter().map(|q| w(0, 6, q)).fold(0.0, f64::max);
    assert!(b.len() > 10 && w(0, 6, &b[0]) < 0.3 * widest && w(2, 4, &b[b.len() - 1]) < 0.3 * widest);
    // a handle two spaces up: meanwhile not where it was too
    let ink = |s: &Session| s.score_ops().iter().filter(|o| o.is(Kind::Tri) && !is_sel(o)).count();
    let still = ink(&s);
    let during = s.drag_with(h[0], (h[0].0, h[0].1 - 2.0 * sp), LMB, ink);
    assert!(still > 10 && during < still - 10, "{still} {during}");
    assert_eq!((shape().as_str(), s.last_undo().as_str()), ("0,0,0,-2,0,0,0,0", "reshape slur"));
    let (e, now) = pins(&s);
    assert!((now[0].1 - h[0].1 + 2.0 * sp).abs() <= 1.5);
    // its end, with Shift: a quarter as far, its handle along
    s.drag_with(e[1], (e[1].0 + 4.0 * sp, e[1].1), LMB | SHIFT, |_| ());
    assert_eq!(shape(), "0,0,0,-2,1,0,1,0");
    let e = pins(&s).0[0];
    assert!(s.menu_text(e).contains("Reset shape|Delete slur"));
    s.menu(e, "Reset shape");
    assert_eq!((shape().as_str(), s.last_undo().as_str()), ("", "reset slur shape"));
    // let go: that frame has it where it was dropped
    let top = |ops: &[Op]| band(ops).iter().flat_map(|q| q.iter().skip(1).step_by(2).copied().collect::<Vec<_>>()).fold(f64::MAX, f64::min);
    let h2 = pins(&s).1[1];
    s.mouse(h2, LMB);
    for k in 1..5 { s.mouse((h2.0, h2.1 - 0.5 * sp * k as f64), LMB) }
    s.up();
    let at_once = top(&s.shown());
    s.idle(2);
    assert!((at_once - top(&s.ops())).abs() < 1.0, "no flash of the old one");
    // the other side
    let heads = s.heads()[..3].iter().map(|h| h.1).sum::<f64>() / 3.0;
    let side = || { let y: Vec<f64> = band(&s.ops()).iter().map(|q| q[1]).collect(); (y.iter().sum::<f64>() / y.len() as f64 - heads).signum() };
    let was = side();
    s.typed("x");
    assert_eq!((side(), s.track_data(0, "slurs_flip").as_str(), s.last_undo().as_str()), (-was, "0", "flip slur"));
    s.typed("x");
    assert_eq!(side(), was);
}

// ---- how slurred notes play ----

fn slurs_side_by_side() {
    let s = edit(scale());
    slur(&s, 0, 1);
    slur(&s, 2, 3);
    assert_eq!(ends(&s)[..4], [998, 1920, 2918, 3802], "20 ms into the next inside one; up to the next slur's first; 20 ms short before a note not slurred");
    assert_eq!(as_written(&s)[..4], [0, 1, 2, 3].map(|i| (i * 960, 960, false)), "written as before");
    slur(&s, 2, 3);
    assert_eq!((ends(&s)[1], s.slurs(0)), (1882, vec![(0, 1900)]), "the second taken away: the first's last short now");
    s.tab_menu("midi", 0);
    let m = s.win(|w| w.last_menu.clone());
    assert!(m.contains("Push to MIDI") && !m.contains("Break between slurs"), "{m}");
    drop(s);
    let s = edit(scale());
    slur(&s, 0, 3);
    assert_eq!(ends(&s)[..4], [998, 1958, 2918, 3802]);
    s.pick(1);
    s.keys_with(&[UP], SHIFT);
    assert_eq!(ends(&s)[..4], [998, 1958, 2918, 3802], "an edit inside it");
    drop(s);
    let s = edit(scale());
    slur(&s, 2, 3);
    slur(&s, 0, 1);
    assert_eq!((s.slurs(0), ends(&s)[1]), (vec![(0, 1900), (1901, 3839)], 1920), "one put right before another");
}

fn a_slur_before_staccato_chords() {
    let mut v = line(&[72, 76, 79, 77], Q / 2);
    for i in 2..4 { for p in [81, 86] { v.push(n(i * Q, (i + 1) * Q, p)) } }
    let mut p = flute(8.0, &v);
    p.tracks[0].items[0].ccs = vec![cc(1919, 15, 3), cc(3839, 15, 0)];
    let s = edit(p);
    slur(&s, 0, 3);
    s.keys(&[ESC]);
    assert_eq!(s.played(0)[..4].iter().map(|n| n.1).collect::<Vec<_>>(), [509, 989, 1469, 1882], "its last 20 ms short");
    assert_eq!(as_written(&s)[3], (1440, 480, false));
    let chords: Vec<_> = s.played(0)[4..].iter().map(|n| (n.0, n.1)).collect();
    assert_eq!(chords, [(1920, 2880), (1920, 2880), (2880, 3840), (2880, 3840)]);
    slur(&s, 0, 3);
    assert_eq!(ends(&s)[..4], [480, 960, 1440, 1920], "taken away: as written");
}

fn an_older_version_s_slurs() {
    // (on a tick after their first note, note 2 played into note 3)
    let mut p = scale_cc(&[cc(1, 19, 1), cc(1919, 19, 0), cc(1921, 19, 1), cc(3839, 19, 0)]);
    p.tracks[0].items[0].notes[1].e = 1939;
    p.tracks[0].items[0] = p.tracks[0].items[0].clone().data("written", "960:74:960:979");
    let s = edit(p);
    s.pick(3);
    s.keys(&[UP]);
    assert_eq!((s.slurs(0), ends(&s)[1], as_written(&s)[1]), (vec![(0, 1900), (1901, 3839)], 1920, (960, 960, false)), "timed afresh at the next edit");
}

// ---- the key ----

fn the_score_s_key() {
    let s = edit(scale());
    s.pick(7);
    s.typed("n");
    for (l, sharp) in [("f", true), ("c", true), ("f", true), ("c", true), ("f", true), ("d", false), ("a", false), ("f", true)] {
        s.typed(l);
        if sharp { s.keys_with(&[UP], SHIFT) }
    }
    assert_eq!(s.data("score_key"), "0,0", "found once, kept: not D major for these F sharps");
    drop(s);
    let s = edit(scale().data("score_key", "2,0"));
    let x = s.heads()[0].0;
    assert_eq!(s.glyphs_of(glyph::SHARP).iter().filter(|o| o.x < x - 10.0).count(), 2, "one kept: shown whatever the notes");
    s.pick(2);
    s.keys(&[UP]);
    assert_eq!(s.pitches(0)[2], 78, "a step up in D");
    drop(s);
    let s = edit(scale());
    s.pick(2);
    let by = |k: i64, cap: i64| { s.keys_with(&[k], cap); s.pitches(0)[2] };
    assert_eq!([by(UP, 0), by(UP, SHIFT), by(DOWN, 0)], [77, 78, 76], "in C; a semitone; a step down");
}

fn a_rest_deleted() {
    let mut p = flute(8.0, &[n(0, Q, 72), n(2 * Q, 3 * Q, 76), n(3 * Q, 4 * Q, 77), n(4 * Q, 5 * Q, 79), n(5 * Q, 6 * Q, 81)]);
    p.tracks[0].items[0].ccs = vec![cc(1919, 15, 3), cc(2879, 15, 0)];
    let s = edit(p);
    let r = s.glyphs_of(glyph::REST_QUARTER)[0].clone();
    s.click((r.x + 3.0, r.base() - 0.1 * r.size));
    s.keys(&[DELETE]);
    assert_eq!(s.played(0).iter().map(|n| (n.0, n.2)).collect::<Vec<_>>(), [(0, 72), (960, 76), (1920, 77), (3840, 79), (4800, 81)], "its bar's notes after it back, the next bar's not");
    assert_eq!((s.last_undo().as_str(), s.lane(0, 15)), ("delete rest", vec![(959, 3), (1919, 0)]), "the staccato with its note");
}

// ---- bars' widths, note spacing ----

fn bars_made_wider() {
    let s = edit(scale());
    let gap = |h: &[P]| h[1].0 - h[0].0;
    let was = gap(&s.heads());
    s.click(s.between(0, 1));
    s.keys_with(&[RIGHT, RIGHT], ALT);
    assert_eq!(s.data("bar_widths"), "0:1.21");
    assert!(gap(&s.heads()) > was * 1.15, "its notes with it");
    s.keys_with(&[LEFT], ALT | SHIFT);
    assert_eq!(s.data("bar_widths"), "0:1.186", "finer");
    let at = s.between(0, 1);
    s.menu((at.0, at.1 + 4.0), "Bar width>As the score spaces it");
    assert_eq!(s.data("bar_widths"), "");
}

fn space_between_notes_by_hand() {
    let was = edit(scale()).heads();
    // (how far each head is from where the score puts it, in spaces: 9 pixels each)
    let moved = |h: &[P]| h.iter().zip(&was).map(|(a, b)| ((a.0 - b.0) / 9.0 * 100.0).round() / 100.0).collect::<Vec<_>>();
    let s = edit(scale().data("note_space", "1:0.5;2:2"));
    assert_eq!(moved(&s.heads()), [0.0, 0.5, 2.5, 2.5, 2.5, 2.5, 2.5, 2.5], "kept with the project: the notes after them moved with them");
    drop(s);
    let s = edit(scale());
    let at = was[2];
    let (live, kept) = s.drag_with(at, (at.0 + 18.0, at.1 + 1.0), LMB, |s| (moved(&s.heads()), s.data("note_space")));
    assert_eq!((live, kept.as_str()), (vec![0.0, 0.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0], ""), "dragged sideways: two spaces before it as it goes, nothing kept yet");
    assert_eq!((s.data("note_space").as_str(), s.pitches(0), s.last_undo().as_str()), ("2:2", SCALE.to_vec(), "note spacing"), "let go: kept, one undo step, its pitch as it was");
    let at = s.heads()[2];
    s.drag(at, (at.0 - 13.0, at.1 - 1.0));
    assert_eq!((s.data("note_space").as_str(), moved(&s.heads())[2]), ("2:0.5", 0.5), "back by a space and a half, by quarters: from what it had");
    let at = s.heads()[2];
    s.drag(at, (at.0 + 3.0, at.1 - 5.0));
    assert_eq!((s.pitches(0)[2], s.data("note_space").as_str()), (77, "2:0.5"), "up: a step, its room as it was");
    let at = s.heads()[2];
    s.drag(at, (at.0 - 60.0, at.1));
    let h = s.heads();
    assert!(h[2].0 - h[1].0 > 13.0 && h[2].0 - h[1].0 < was[2].0 - was[1].0 - 9.0, "nearer the note before, no nearer than it needs: {:?}", moved(&h));
    s.keys(&[26]);
    assert_eq!(s.data("note_space"), "2:0.5", "Ctrl+Z: the room as it was");
}

// ---- bars put in ----

fn a_bar_put_in() {
    let s = edit(scale());
    let insert = || s.keys_with(&[2], CTRL | SHIFT);
    // (the first note of each bar's worth of music, in quarters)
    let qn = || { let mut v: Vec<i64> = s.clips(0).iter().flat_map(|&c| s.h.notes(c).into_iter().map(move |n| (s.h.clip_qn(c, n.start).unwrap() * 4.0).round() as i64 / 4)).collect(); v.sort(); v };
    s.click(s.between(0, 1));
    insert();
    assert_eq!((qn(), s.last_undo().as_str()), (vec![0, 1, 2, 3, 8, 9, 10, 11], "insert bar"), "after bar 1");
    insert();
    assert_eq!(qn(), [0, 1, 2, 3, 12, 13, 14, 15], "again: after the new one, selected");
    drop(s);
    let s = edit(scale());
    s.h.set_edit_cursor(2.5, false, false);
    s.keys_with(&[2], CTRL | SHIFT);
    assert_eq!((s.starts(0), s.last_undo().as_str()), ((0..8).map(|i| i * Q).collect(), "insert bar"), "none selected: after the cursor's, bar 2");
    drop(s);
    // the music's last bar: its clip longer, the new bar the instrument's
    let one = || edit(flute(2.0, &quarters(0, &[72, 73, 74, 75])));
    let bars = |s: &Session| s.marks_of("barnum").len() + 1;
    let len = |s: &Session| s.h.items(s.track(0)).unwrap()[0].len;
    let s = one();
    assert_eq!(bars(&s), 1);
    s.click(s.between(0, 1));
    s.keys_with(&[2], CTRL | SHIFT);
    assert_eq!((len(&s), bars(&s)), (4.0, 2));
    drop(s);
    let s = one();
    s.pick(3);
    s.typed("ncdef");
    assert_eq!((s.starts(0)[4..].to_vec(), bars(&s)), (vec![3840, 4800, 5760, 6720], 2), "typed past the end");
    assert!(len(&s) >= 4.0);
}
}
