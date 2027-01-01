//! A selected bar transposed (Ctrl+Up: an octave): its notes move up on their staff, the staves and their barlines stay
//! where they are (the staves were spaced from their notes' ink on every layout, so the notes kept their place on the
//! page and the staff, its barlines and every staff below it, moved down under them instead). Scroll view and page view;
//! in the scroll view the second staff's bar (the first staff still makes room over the score for notes rising past its
//! top).
use crate::common;
use common::draw::Kind;
use common::*;
use std::collections::{BTreeMap, BTreeSet};

const FLUTE: [i32; 8] = [72, 74, 76, 77, 79, 81, 83, 84];
const OBOE: [i32; 8] = [65, 67, 69, 70, 72, 74, 76, 77];

fn pitches(s: &Session, t: usize) -> Vec<i32> { let mut v = s.notes_of(t); v.sort_by_key(|n| n.s); v.iter().map(|n| n.p).collect() }
/// the staves' tops, each notehead's top by (staff, tick)
fn places(s: &Session) -> (Vec<f64>, BTreeMap<(i64, i64), f64>) {
    let tops = list(&s.layout()["staves"]).iter().map(|x| num(&x["top"])).collect();
    (tops, s.find(json!({})).iter().map(|h| ((num(&h["staff"]) as i64, num(&h["ev"]["tick"]) as i64), num(&h["y1"]))).collect())
}
/// the barlines drawn: thin dark rects at least a staff tall (the stems before, 3.5 spaces, aren't)
fn barlines(s: &Session) -> BTreeSet<(i64, i64, i64)> {
    let sp = s.space();
    s.ops().iter().filter(|o| o.is(Kind::Rect) && !o.over && o.c[..3].iter().all(|c| *c < 0.1) && o.w < 3.0 && o.h >= 4.0 * sp - 1.0)
        .map(|o| ((o.x * 10.0).round() as i64, (o.y * 10.0).round() as i64, (o.h * 10.0).round() as i64)).collect()
}

fn transposed(page: bool, staff: usize) {
    let line = |ps: &[i32]| -> Vec<N> { ps.iter().enumerate().map(|(i, &p)| n(i as i64 * Q, (i as i64 + 1) * Q, p)).collect() };
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 8.0, &line(&FLUTE))]), track("Oboe", vec![item(0.0, 8.0, &line(&OBOE))])])
        .setting("page", if page { "1" } else { "0" }));
    s.idle(2);
    s.click(s.bar_point_at(1, 0.6, staff, 2.0));
    let (tops0, heads0) = places(&s);
    let bars0 = barlines(&s);
    s.keys_with(&[UP, UP], CTRL);
    let (tops1, heads1) = places(&s);
    let bars1 = barlines(&s);
    let want: Vec<Vec<i32>> = [FLUTE, OBOE].iter().enumerate().map(|(t, ps)| ps.iter().enumerate().map(|(k, &p)| if t + 1 == staff && k < 4 { p + 24 } else { p }).collect()).collect();
    let dy: BTreeMap<(i64, i64), f64> = heads0.iter().map(|(k, y)| (*k, ((y - heads1[k]) * 100.0).round() / 100.0)).collect();
    let moved: Vec<f64> = dy.iter().filter(|((si, t), _)| *si == staff as i64 && *t < 3840).map(|(_, v)| *v).collect();
    let still: Vec<f64> = dy.iter().filter(|((si, t), _)| !(*si == staff as i64 && *t < 3840)).map(|(_, v)| *v).collect();
    assert!([pitches(&s, 0), pitches(&s, 1)] == [want[0].clone(), want[1].clone()] && tops1 == tops0 && moved == [7.0; 4] && still.iter().all(|v| *v == 0.0)
            && bars0.len() >= 2 && bars0.is_subset(&bars1),
            "{} bar 1 of staff {staff} transposed up two octaves: 24 higher, the staves where they were, its noteheads 7 spaces higher on the staff, the others and the barlines unmoved: {moved:?} {still:?} {:?}",
            if page { "page view:" } else { "scroll view:" }, bars0.difference(&bars1).collect::<Vec<_>>());
}

#[test]
fn in_the_scroll_view() { let _one = alone(); transposed(false, 2) }
#[test]
fn in_the_page_view() { let _one = alone(); transposed(true, 1); transposed(true, 2) }
