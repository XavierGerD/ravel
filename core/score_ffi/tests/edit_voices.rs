//! A second voice: notes put in it and entered in it, unisons, its rests, slurs, stems, articulations and dynamics.
use crate::common;
use common::draw::{glyph, Kind};
use common::edit::*;
use common::*;

/// four quarters, and a voice-2 quarter under (or on) the first
fn two(v1: [i32; 4], v2: i32) -> Project { let mut v = quarters(0, &v1); v.push(n(0, Q, v2).chan(1)); flute(4.0, &v) }
/// (start, pitch, channel)
fn chans(s: &Session) -> Vec<(i64, i32, i32)> { let mut v: Vec<_> = s.notes().iter().map(|n| (n.s, n.p, n.chan)).collect(); v.sort(); v }
/// halves over quarters and a half, in two voices
fn halves(ccs: &[C]) -> Project {
    let mut p = flute(8.0, &[n(0, 2 * Q, 72), n(2 * Q, 4 * Q, 76), n(0, Q, 69).chan(1), n(Q, 2 * Q, 67).chan(1), n(2 * Q, 4 * Q, 65).chan(1)]);
    p.tracks[0].items[0].ccs = ccs.to_vec();
    p
}

both! {
fn notes_put_in_voice_2() {
    let s = edit(flute(8.0, &[n(0, 2 * Q, 72), n(2 * Q, 4 * Q, 76), n(0, Q, 69), n(Q, 2 * Q, 67), n(2 * Q, 3 * Q, 65), n(3 * Q, 4 * Q, 64)]));
    let kinds = || (s.glyphs_of(glyph::HALF).len(), s.glyphs_of(glyph::BLACK).len());
    let midi = s.played(0);
    assert_eq!(kinds().0, 0, "one voice: the halves cut at the quarters");
    let mut low = s.heads();
    low.sort_by(|a, b| b.1.total_cmp(&a.1));
    low.truncate(4);
    let by = |f: fn(f64, f64) -> f64, of: fn(&P) -> f64| low.iter().map(of).reduce(f).unwrap();
    s.drag((by(f64::min, |h| h.0) - 8.0, by(f64::max, |h| h.1) + 6.0), (by(f64::max, |h| h.0) + 8.0, by(f64::min, |h| h.1) - 3.0));
    let mut sel: Vec<i32> = s.notes().iter().filter(|n| n.sel).map(|n| n.p).collect();
    sel.sort();
    assert_eq!(sel, [64, 65, 67, 69]);
    s.typed_with("2", CTRL | ALT);
    assert_eq!((kinds(), s.played(0)), ((2, 4), midi), "two halves over four quarters, the MIDI's notes as they were");
    let stems: Vec<_> = s.score_ops().into_iter().filter(|o| o.is(Kind::Rect) && o.w <= 2.0 && o.h > 15.0).collect();
    let with = |f: &dyn Fn(f64, f64, f64) -> bool| s.heads().iter().filter(|h| stems.iter().any(|t| (t.x - h.0).abs() < 14.0 && f(t.y, t.y + t.h, h.1))).count();
    assert!(with(&|_, b, y| b <= y + 3.0) >= 2 && with(&|a, _, y| a >= y - 3.0) >= 4, "stems up, stems down");
}

fn the_voice_buttons() {
    let s = edit(scale());
    s.click((1000.0, 520.0));
    let v2 = || s.ops().into_iter().find(|o| o.is(Kind::Text) && o.s == "V2").unwrap().c;
    s.palette(1, 6, 2);
    let lit = v2();
    s.palette(1, 6, 1);
    assert_ne!(v2(), lit, "nothing selected: the input's voice alone");
    s.pick(7);
    s.palette(1, 6, 2);
    assert_eq!(s.voice_2(0), [(6720, 84)], "the note selected");
    s.palette(1, 2, 1);
    s.typed("c");
    s.keys(&[ESC]);
    assert!(s.voice_2(0).iter().any(|n| n.0 == 7680), "then the notes entered");
    assert_eq!(v2(), lit);
    s.pick(s.heads().len() - 1);
    s.palette(1, 6, 1);
    assert!(!s.voice_2(0).iter().any(|n| n.0 == 7680), "V1: back");
}

fn the_arrows_keep_to_its_voice() {
    // (voice 2 on the first beat and the third, a gap between: Right goes over it, then, none left, to voice 1)
    let mut v = quarters(0, &[72, 74, 76, 77]);
    v.extend([n(0, Q, 65).chan(1), n(2 * Q, 3 * Q, 64).chan(1)]);
    let s = edit(flute(4.0, &v));
    let sel = |s: &Session| s.notes().iter().filter(|n| n.sel).map(|n| (n.s, n.p)).collect::<Vec<_>>();
    let h = s.hit(0, 65);
    s.click(s.hit_center(&h));
    s.keys(&[RIGHT]);
    assert_eq!(sel(&s), [(2 * Q, 64)], "past the gap, in voice 2");
    s.keys(&[LEFT]);
    assert_eq!(sel(&s), [(0, 65)], "and back");
    s.keys(&[RIGHT, RIGHT]);
    assert_eq!(sel(&s), [(3 * Q, 77)], "none left in voice 2: voice 1's");
    let h = s.hit(0, 72);
    s.click(s.hit_center(&h));
    s.keys(&[RIGHT]);
    assert_eq!(sel(&s), [(Q, 74)], "voice 1's next");
}

fn transposed_in_its_voice() {
    let s = edit(scale());
    s.pick(1);
    s.typed_with("2", CTRL | ALT);
    assert_eq!([0, SHIFT, CTRL].map(|cap| { s.keys_with(&[UP], cap); s.voice_2(0) }), [vec![(960, 76)], vec![(960, 77)], vec![(960, 89)]]);
}

fn unisons() {
    // (a voice-2 note moved onto a voice-1 note, or entered there: both stay)
    let s = edit(two([72, 74, 76, 77], 74));
    let v2 = s.hit(0, 74);
    s.click(s.hit_center(&v2));
    s.keys(&[DOWN]);
    let both = |s: &Session| chans(s).into_iter().filter(|n| n.0 == 0 && n.1 == 72).map(|n| n.2).collect::<Vec<_>>();
    assert_eq!(both(&s), [0, 1]);
    // (their stems opposite: one head, each note a half of it to click)
    let h: Vec<P> = s.find(json!({})).iter().filter(|h| h["note"]["pitch"] == 72).map(|h| s.hit_center(h)).collect();
    assert!(h.len() == 2 && (h[1].0 - h[0].0).abs() < 0.5 && (h[1].1 - h[0].1).abs() > 2.0, "one head: {h:?}");
    drop(s);
    let s = edit(two([72, 74, 76, 77], 74));
    s.palette(1, 6, 2);
    s.palette(1, 2, 1);
    let c5 = s.hit(0, 72);
    s.click(s.hit_center(&c5));
    assert_eq!(both(&s), [0, 1]);
    drop(s);
    // a value given to one of them (clicked on its half of their head: voice 1's the top): its own alone, in the
    // MIDI and the score's layer
    for v in [2, 1] {
        let s = edit(two([72, 74, 76, 77], 72));
        let mut h: Vec<P> = s.find(json!({ "tick": 0 })).iter().filter(|h| h["ev"]["tick"] == 0).map(|h| s.hit_center(h)).collect();
        h.sort_by(|a, b| a.1.total_cmp(&b.1));
        s.click(h[v - 1]);
        s.typed_with("6", ALT);
        let mut got: Vec<_> = s.notes().iter().filter(|n| n.s == 0).map(|n| (n.chan, n.e)).collect();
        got.sort();
        assert_eq!(got, if v == 2 { [(0, 960), (1, 1920)] } else { [(0, 1920), (1, 960)] });
        let layer = s.clip_data(0, 0, "layer");
        assert_eq!((layer.contains("0:72:1920"), layer.contains("0:200:1920")), (v == 1, v == 2), "{layer}");
    }
}

fn repeated_in_its_voice() {
    for v in [2, 1] {
        let s = edit(two([72, 74, 76, 77], 69));
        let h = s.hit(0, if v == 2 { 69 } else { 72 });
        s.click(s.hit_center(&h));
        s.typed("r");
        let got: Vec<_> = chans(&s).into_iter().filter(|n| n.0 < 1920).collect();
        assert_eq!(got, if v == 2 { vec![(0, 69, 1), (0, 72, 0), (960, 69, 1), (960, 74, 0)] } else { vec![(0, 69, 1), (0, 72, 0), (960, 72, 0)] }, "voice {v}: the other's notes stay");
    }
}

fn rests_and_slurs_out_of_the_way() {
    let s = edit(two([60, 62, 64, 65], 57));
    let heads = s.heads();
    let first = heads.iter().map(|h| h.0).fold(f64::MAX, f64::min);
    let low = heads.iter().filter(|h| h.0 > first + 20.0).map(|h| h.1).fold(f64::MIN, f64::max);
    let tops: Vec<f64> = [(glyph::REST_QUARTER, "restQuarter"), (glyph::REST_HALF, "restHalf")].iter()
        .flat_map(|(g, name)| s.glyphs_of(g).into_iter().map(move |o| o.base() - score_core::glyphs::glyph(name).y1 * o.size / 4.0)).collect();
    assert!(!tops.is_empty() && tops.iter().all(|&t| t > low + 4.0), "voice 2's rests under voice 1's notes: {tops:?} {low}");
    drop(s);
    let mut p = two([60, 62, 64, 65], 53);
    p.tracks[0].items[0].notes[4].e = 4 * Q;
    let s = edit(p);
    let at = |i: i64, p: i32| s.hit_center(&s.hit(i * Q, p));
    let v1 = [at(0, 60), at(1, 62), at(2, 64)];
    s.click(v1[0]);
    s.click_with(v1[2], LMB | SHIFT);
    s.typed("s");
    let slur: Vec<f64> = s.shapes().iter().filter(|o| o.pts.len() == 8 && o.x >= v1[0].0 - 10.0 && o.x <= v1[2].0 + 10.0).flat_map(|o| o.pts.iter().skip(1).step_by(2).copied().collect::<Vec<_>>()).collect();
    assert!(!slur.is_empty() && slur.iter().all(|&y| v1.iter().all(|h| y < h.1)), "voice 1's slur over its notes");
}

fn a_voice_listed_by_an_older_project() {
    let s = edit({ let mut p = scale(); p.tracks[0].items[0] = p.tracks[0].items[0].clone().data("voice", "960:74"); p });
    s.idle(3);
    assert_eq!((s.voice_2(0), s.clip_data(0, 0, "voice").as_str()), (vec![(960, 74)], ""), "onto channel 2, the list cleared");
}

fn markings_of_a_voice() {
    let s = edit(scale());
    s.pick(1);
    s.typed_with("2", CTRL | ALT);
    s.key_menu(CTRL_E, "f");
    s.note_menu(1, "Articulation>Staccato");
    s.pick(0);
    s.key_menu(CTRL_E, "pp");
    let of = |cc: i32| { let mut v: Vec<_> = s.ccs_of(0, cc).iter().map(|c| (c.t, c.v, c.chan)).collect(); v.sort(); v };
    let (dy, st) = (of(11), of(15));
    assert!(dy.contains(&(959, 96, 1)) && dy.contains(&(0, 33, 0)) && !dy.iter().any(|c| c.1 == 96 && c.2 == 0), "{dy:?}");
    assert!(st.iter().any(|c| c.1 != 0) && st.iter().all(|c| c.1 == 0 || c.2 == 1), "{st:?}");
    let y = |d: &str| s.score_ops().into_iter().find(|o| o.face == "Leland Text" && o.s == dynamic(d)).unwrap().y;
    let h: Vec<f64> = s.heads().iter().map(|h| h.1).collect();
    let (top, low) = (h.iter().copied().fold(f64::MAX, f64::min), h.iter().copied().fold(f64::MIN, f64::max));
    assert!(y("pp") < top - 20.0 && y("f") > low + 10.0, "voice 1's over the staff, voice 2's under");
    assert_eq!(s.glyphs_of(glyph::DOT).len(), 1);
}

fn stems_flipped_one_at_a_time() {
    let s = edit(halves(&[]));
    let stems = || [(72, "C5"), (69, "A4")].map(|(p, _)| str_of(&s.hit(0, p)["ev"]["stem"]));
    let flip = |p: i32| { let h = s.hit(0, p); s.click(s.hit_center(&h)); s.typed("x"); stems() };
    assert_eq!((stems(), flip(72), flip(69)), (["up", "down"].map(String::from), ["down", "down"].map(String::from), ["down", "up"].map(String::from)));
}

fn articulations_on_the_stems_side() {
    let on = |v: i32, t: i64, chan: i32| C { chan, ..cc(t, 15, v) };
    let s = edit(halves(&[on(3, 0, 0), on(0, 959, 0), on(3, 0, 1), on(0, 959, 1)]));
    // (which stem its chord has: the dot's middle, the stem's end)
    let dots = || {
        let find = |stem: &str| s.marks_of("artic").into_iter().find(|m| m["tick"] == 0 && m["ev"]["stem"] == stem).unwrap();
        ["up", "down"].map(|d| { let m = find(d); ((num(&m["y1"]) + num(&m["y2"])) / 2.0, num(&m["ev"]["tip"]), s.mark_center(&m)) })
    };
    let was = dots();
    assert!(was[0].0 < was[0].1 && was[1].0 > was[1].1, "over the one's end, under the other's: {was:?}");
    s.click(was[1].2);
    assert_eq!(s.picked(), "artic");
    s.typed("x");
    let now = dots();
    assert!(now[0].0 == was[0].0 && now[1].0 < now[1].1, "voice 2's flipped alone: {now:?}");
}
}
