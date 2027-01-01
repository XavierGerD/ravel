//! Bars selected and what's done with them, staves dragged up and down on a line of the page.
use crate::common;
use common::draw::Kind;
use common::edit::*;
use common::*;

const BOTH_BARS: [i64; 8] = [0, 960, 1920, 2880, 3840, 4800, 5760, 6720];

both! {
fn bars_selected() {
    let s = edit(scale());
    let (h, bar1, bar2) = (s.heads(), s.between(0, 1), s.between(4, 5));
    s.click(bar1);
    let b = s.boxes();
    assert_eq!((s.selected(0), b.len()), (BOTH_BARS[..4].to_vec(), 1), "a click between notes: the bar, its notes too");
    assert!(b[0].x < h[0].0 && h[3].0 < b[0].x + b[0].w && b[0].x + b[0].w < h[4].0, "a box around it: {b:?} {h:?}");
    s.click_with(bar2, LMB | SHIFT);
    let b = s.boxes();
    assert!(s.selected(0) == BOTH_BARS && b.len() == 1 && b[0].x + b[0].w > h[7].0, "Shift+click: to that one");
    s.keys_with(&[UP], SHIFT);
    assert_eq!((s.pitches(0), s.selected(0), s.boxes().len()), (SCALE.map(|p| p + 1).to_vec(), BOTH_BARS.to_vec(), 1), "transposed, still selected");
    s.typed("3");
    assert_eq!((s.notes().len(), s.selected(0).len(), s.boxes().len()), (16, 16, 1), "thirds over all of it, selected");
    s.keys(&[ESC]);
    assert_eq!((s.selected(0).len(), s.boxes().len()), (0, 0));
}

fn bars_selected_by_keys() {
    let s = edit(scale());
    let (bar1, bar2) = (s.between(0, 1), s.between(4, 5));
    s.click(bar1);
    s.keys(&[RIGHT]);
    assert_eq!(s.selected(0), BOTH_BARS[4..], "bar 2");
    s.keys_with(&[LEFT], SHIFT);
    assert_eq!(s.selected(0), BOTH_BARS, "grown back to bar 1");
    s.keys(&[RIGHT, ESC]);
    s.click(bar2);
    s.keys(&[DELETE]);
    assert_eq!((s.starts(0), s.boxes().len()), (BOTH_BARS[..4].to_vec(), 1), "bar 2 emptied, still selected");
    s.typed("g");
    s.keys(&[ESC]);
    assert_eq!(s.starts(0), BOTH_BARS[..5], "a letter there: note input from its start");
    s.pick(0);
    assert_eq!((s.boxes().len(), s.selected(0)), (0, vec![0]), "a note clicked: no bar");
    s.click((bar1.0, bar1.1 + 120.0));
    assert_eq!((s.boxes().len(), s.selected(0).len()), (0, 0), "off the staves: nothing");
}

fn a_bar_s_box_while_zooming() {
    let s = edit(scale());
    s.click(s.between(0, 1));
    for k in 0..10 {
        s.win(|w| (w.mx, w.my, w.cap, w.wheel) = (600.0, 264.0, CTRL, if k < 5 { 120.0 } else { -120.0 }));
        s.frame();
        let sel = draw_sel();
        assert_eq!(s.shown().iter().filter(|o| o.is(Kind::Frame) && o.coloured(sel) && near(o.c[3], 0.9)).count(), 1, "frame {k}");
    }
    s.up();
}
}
fn draw_sel() -> [f64; 3] { common::draw::colour("sel") }

const FLUTE: [i32; 12] = [72, 74, 76, 77, 79, 81, 83, 84, 86, 88, 89, 91];
const OBOE: [i32; 12] = [65, 67, 69, 70, 72, 74, 76, 77, 79, 81, 82, 84];
/// a flute and an oboe, three bars
fn two(ccs: &[C]) -> Project { project(vec![track("Flute", vec![item(0.0, 12.0, &quarters(0, &FLUTE))]), track("Oboe", vec![item(0.0, 12.0, &quarters(0, &OBOE)).ccs(ccs)])]) }
/// ...24 bars of them, on several lines
fn two_long() -> Project { project(vec![track("Flute", vec![item(0.0, 96.0, &run_of(0, 96, |i| 72 + (i + 1) % 12))]), track("Oboe", vec![item(0.0, 96.0, &run_of(0, 96, |i| 64 + (i + 1) % 8))])]) }
fn systems(s: &Session) -> Vec<Value> { list(&s.pages()["systems"]) }

both! {
fn bars_of_two_staves() {
    let s = edit(two(&[]));
    let h = s.heads();
    let (fl, ob): (Vec<P>, Vec<P>) = (h.iter().step_by(2).copied().collect(), h.iter().skip(1).step_by(2).copied().collect());
    s.click(((fl[0].0 + fl[1].0) / 2.0, fl[0].1));
    assert_eq!((s.selected(0), s.selected(1)), (BOTH_BARS[..4].to_vec(), vec![]));
    s.click_with(((ob[4].0 + ob[5].0) / 2.0, ob[0].1), LMB | SHIFT);
    let b = s.boxes();
    assert_eq!((s.selected(0), s.selected(1), b.len()), (BOTH_BARS.to_vec(), BOTH_BARS.to_vec(), 1));
    assert!(b[0].y < fl[0].1 && b[0].y + b[0].h > ob[0].1 && b[0].x + b[0].w < fl[8].0, "one box over both: {b:?}");
    s.keys(&[DELETE]);
    assert_eq!([0, 1].map(|t| s.starts(t)), [[7680, 8640, 9600, 10560]; 2].map(|a| a.to_vec()), "bar 3 stays");
}
}

#[test]
fn page_setup() {
    let _one = alone();
    let s = Session::new(two(&[]));
    s.idle(3);
    s.type_in("6|1.5|4");
    s.tab_menu("layout", "Page setup");
    assert_eq!(["staff_mm", "default_staff_gap", "default_group_gap"].map(|k| s.setting(k)), ["6", "1.5", "4"]);
}

#[test]
fn a_staff_dragged_down() {
    let _one = alone();
    // each line: how much taller than the score, how far its last staves are moved
    let rooms = |s: &Session| { let h = num(&s.layout()["height"]); systems(s).iter().map(|l| (l["h"].as_f64().map_or(0.0, |v| v - h), list(&l["bands"]).last().map_or(0.0, |b| num(&b["dy"])))).collect::<Vec<_>>() };
    let s = Session::new(two_long());
    s.idle(3);
    let was = rooms(&s);
    let at = s.staff_spot(1, 2);
    s.click(at);
    s.drag(at, (at.0, at.1 + 2.0 * s.space()));
    s.idle(2);
    let now = rooms(&s);
    assert_eq!((s.data("line_gaps"), s.track_data(0, "gap")), (format!("0:{}:0=2;", guid(1)), String::new()), "kept by the line's first bar and the staff");
    assert!(was.len() >= 2 && was.iter().all(|r| near(r.0, 0.0) && near(r.1, 0.0)));
    assert!(near(now[0].0, 2.0) && near(now[0].1, -2.0) && now[1..].iter().all(|r| near(r.0, 0.0) && near(r.1, 0.0)), "on that line alone: {now:?}");
    drop(s);

    // a line's first staff: the room over the line
    let s = Session::new(two_long());
    s.idle(3);
    let was = systems(&s);
    let at = s.staff_spot(2, 1);
    s.click(at);
    s.drag(at, (at.0, at.1 + 2.0 * s.space()));
    s.idle(2);
    let now = systems(&s);
    assert_eq!(s.data("line_gaps"), format!("{}:line=2;", num(&was[1]["m1"]) as i64 - 1));
    let y = |l: &Value| (num(&l["page"]), num(&l["y"]));
    assert_eq!(y(&was[0]), y(&now[0]), "the first line where it was");
    assert!(near(y(&now[1]).1 - y(&was[1]).1, 2.0));
    for (a, b) in was.iter().zip(&now).skip(1) { if y(a).0 == y(&was[1]).0 && y(b).0 == y(a).0 { assert!(near(y(b).1 - y(a).1, 2.0), "the ones after it too: {a} {b}") } }
}

#[test]
fn a_note_past_where_the_staves_meet() {
    let _one = alone();
    // (the oboe pulled up close under the flute's low C)
    let mut p = two_long().data("line_gaps", &format!("0:{}:0=-4;", guid(1)));
    p.tracks[0].items[0].notes[0].p = 60;
    let s = Session::new(p);
    s.idle(3);
    let h = s.find(json!({})).into_iter().find(|h| h["staff"] == 1 && h["ev"]["tick"] == 0 || h["staff"] == 1 && h["tick"] == 0).expect("the low C");
    let (at, placed) = (s.hit_center(&h), s.placed());
    let by_band = placed.screen((num(&h["x1"]) + num(&h["x2"])) / 2.0, (num(&h["y1"]) + num(&h["y2"])) / 2.0);
    assert!((by_band.1 - at.1).abs() > 1.0, "drawn past where the bands meet: {at:?} {by_band:?}");
    s.click(at);
    assert_eq!((s.selected(0), s.selected(1)), (vec![0], vec![]), "still the flute's");
}

/// a flute, an oboe hidden on the first line, a clarinet
fn hidden_oboe(fl: impl Fn(i64) -> i64, cl: impl Fn(i64) -> i64) -> Project {
    project(vec![track("Flute", vec![item(0.0, 48.0, &run_of(0, 48, fl))]), track("Oboe", vec![item(0.0, 48.0, &[n(40 * Q, 41 * Q, 72)])]), track("Clarinet", vec![item(0.0, 48.0, &run_of(0, 48, cl))])])
        .data("hide_staves", &format!("0:{}:0", guid(1)))
}
#[test]
fn a_dynamic_far_under_its_staff() {
    let _one = alone();
    let mut p = hidden_oboe(|i| 31 + i % 3, |i| 60 + i % 5);
    p.tracks[0].items[0].ccs = vec![cc(0, 11, 33)];
    p.tracks[0] = p.tracks[0].clone().data("clef", "treble");
    let s = Session::new(p);
    s.idle(3);
    let m = s.marks_of("dyn").remove(0);
    let under = (num(&m["y1"]) + num(&m["y2"])) / 2.0 - num(&s.layout()["staves"][0]["top"]) - 2.0;
    assert!(under > 12.0 && !list(&systems(&s)[0]["bands"]).is_empty(), "{under} spaces from its staff's middle");
    s.click(s.mark_center(&m));
    assert_eq!(s.st()["sel_mark"], m["i"], "clicked as its own");
}

#[test]
fn a_staff_dragged_under_a_hidden_one() {
    let _one = alone();
    let s = Session::new(hidden_oboe(|i| 72 + i % 5, |i| 67 + i % 5));
    s.idle(3);
    let tops = || { let (p, l) = (s.placed(), systems(&s)); [1, 3].map(|k: usize| num(&p.lay["staves"][k - 1]["top"]) - p.staff_dy(&l[0], k).unwrap()) };
    let drag = |by: f64| { let at = s.staff_spot(1, 3); s.click(at); s.drag(at, (at.0, at.1 + by * s.space())); tops() };
    let t0 = tops();
    let t1 = drag(2.0);
    assert_eq!(s.data("line_gaps"), format!("0:{}:0=2;", guid(2)));
    assert!(near(t1[1] - t1[0], t0[1] - t0[0] + 2.0), "{t0:?} {t1:?}");
    let t2 = drag(-30.0);
    assert!(near(t2[1] - t2[0], 5.0), "far up: a space from the flute: {t2:?}");
}

both! {
fn staves_near_and_their_marks_with_them() {
    let s = edit(two(&[cc(0, 11, 100), cc(0, 15, 3)]));
    let of = || {
        let top = [0, 1].map(|i| num(&s.layout()["staves"][i]["top"]));
        let m = |k: &str| s.marks(json!({})).into_iter().find(|m| m["kind"] == k && m["staff"] == 2).map(|m| (s.mark_center(&m).1, num(&m["y1"]) - top[1])).unwrap_or_else(|| panic!("no {k}"));
        (top, m("dyn"), m("artic"), s.heads()[1].1)
    };
    let (top, d0, a0, h0) = of();
    assert!(top[1] - top[0] - 4.0 < 6.0, "no further apart than their notes need: {top:?}");
    let at = { let h = s.heads(); ((h[1].0 + h[3].0) / 2.0, h[1].1) };
    s.click(at);
    s.drag(at, (at.0, at.1 + 2.0 * s.space()));
    let (_, d1, a1, h1) = of();
    let by = h1 - h0;
    assert!((by - 2.0 * s.space()).abs() < 1.5, "two spaces down: {by}");
    for (a, b) in [(d0, d1), (a0, a1)] { assert!((b.0 - a.0 - by).abs() < 1.5 && near(a.1, b.1), "its dynamic, its articulation too: {a:?} {b:?}") }
}
}
