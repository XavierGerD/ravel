//! A MIDI lane under a staff (the MIDI tab's): its notes' velocities as bars, a bar taken hold of picking its note, the
//! selected notes' bars dragged with their value by the mouse, a curve drawn across it, each written to the MIDI as one
//! step; a controller's lane (its picker on CC11): its points and the line through them, a point dragged, a curve
//! drawn; the Link modes that don't send the score's changes to the MIDI writing nothing and saying why; the lane drawn
//! again where the score has it when a line is folded, a section's barlines through it.
use crate::common;
use common::draw::{glyph, Kind, Op};
use common::*;

/// pixels a space, and a value (the lane's 4.8 spaces of 0 to 127)
const SP: f64 = 9.0;
const PER: f64 = 4.8 * SP / 127.0;

fn flute_of(vels: &[i32]) -> Project { flute(8.0, &vels.iter().enumerate().map(|(i, &v)| n(i as i64 * Q, (i as i64 + 1) * Q, 72 + 2 * i as i32).vel(v)).collect::<Vec<_>>()) }
fn opened(p: Project) -> Session {
    let s = Session::new(p);
    s.idle(3);
    assert_eq!(s.space(), SP);
    s.act("midi_lane", json!({ "staff": 1 }));
    s.idle(3);
    s
}
fn vels(s: &Session) -> Vec<i32> { let mut v: Vec<(i64, i32)> = s.notes_of(0).iter().map(|n| (n.s, n.vel)).collect(); v.sort(); v.into_iter().map(|n| n.1).collect() }
fn selected(s: &Session) -> Vec<bool> { let mut v: Vec<(i64, bool)> = s.notes_of(0).iter().map(|n| (n.s, n.sel)).collect(); v.sort(); v.into_iter().map(|n| n.1).collect() }
fn is_bar(o: &Op) -> bool { o.is(Kind::Rect) && o.x > 90.0 && (o.c[3] - 0.6).abs() < 1e-6 && o.w < 8.0 }
/// the lane's velocity bars' caps, left to right: (centre x, top y)
fn caps(ops: &[Op]) -> Vec<P> { let mut v: Vec<P> = ops.iter().filter(|o| is_bar(o)).map(|o| (o.x + o.w / 2.0, o.y)).collect(); v.sort_by(|a, b| a.0.total_cmp(&b.0)); v }
fn is_cover(o: &Op) -> bool { o.is(Kind::Rect) && o.x > 90.0 && o.c == [1.0; 4] && (o.h - 56.0).abs() < 0.5 }
/// the lane as drawn again over the score while it's edited (after the page put over it): its bars, whether each is in
/// the accent, its heads' radii; None: not drawn again
fn over_lane(ops: &[Op]) -> Option<(Vec<P>, Vec<bool>, Vec<f64>)> {
    let at = ops.iter().position(is_cover)?;
    let bars: Vec<&Op> = ops[at..].iter().filter(|o| is_bar(o)).collect();
    let radii: Vec<f64> = ops[at..].iter().filter(|o| o.is(Kind::Circle)).map(|o| o.w).take(bars.len()).collect();
    Some((bars.iter().map(|o| (o.x + o.w / 2.0, o.y)).collect(), bars.iter().map(|o| o.c[2] > o.c[0] + 0.1).collect(), radii))
}
fn said(ops: &[Op], from: &str) -> Vec<String> { ops.iter().filter(|o| o.is(Kind::Text) && o.s.starts_with(from)).map(|o| o.s.clone()).collect() }
fn undos(s: &Session) -> Vec<String> { s.undo() }

#[test]
fn velocities_dragged() {
    let _one = alone();
    let s = Session::new(flute_of(&[40, 80, 120, 100]));
    s.idle(3);
    let heads = s.heads();
    s.act("midi_lane", json!({ "staff": 1 }));
    s.idle(3);
    let bars = caps(&s.ops());
    assert!(bars.len() == 4 && bars.iter().zip(&heads).all(|(b, h)| (b.0 - h.0).abs() < 1.0), "a lane: a bar under each head: {bars:?} {heads:?}");
    assert_eq!(s.heads(), heads, "...opening it moved no note");
    let foot = bars.iter().map(|b| b.1).fold(f64::MIN, f64::max) + 40.0 * PER;      // (0's line: the softest bar's foot)

    s.click((bars[1].0, bars[1].1 + 4.0));
    assert_eq!(selected(&s), [false, true, false, false], "a bar clicked: its note picked, alone");
    let steps = undos(&s);
    assert_eq!(vels(&s), [40, 80, 120, 100], "...nothing written");

    let (x, y) = (bars[1].0, bars[1].1 + 4.0);
    let ops = s.drag_with((x, y), (x, y - 30.0 * PER), LMB, |s| s.ops());
    assert_eq!(said(&ops, "Velocity"), ["Velocity 110 (+30)"], "dragging: its value by the mouse");
    let r = over_lane(&ops).expect("the lane drawn again over itself");
    assert_eq!(r.0.iter().zip([40, 110, 120, 100]).map(|(b, v)| (b.1 - (foot - v as f64 * PER)).round()).collect::<Vec<_>>(), [0.0; 4], "...its bars at their new heights, none where it was: {r:?}");
    assert_eq!(r.1, [false, true, false, false], "...the bar dragged in the accent, the others as they were");
    assert!(r.2.len() == 4 && r.2.iter().all(|w| (w - 0.35 * SP).abs() < 0.01), "...each bar's head round, as wide as 0.7 of a space: {:?}", r.2);
    assert_eq!(vels(&s), [40, 110, 120, 100], "let go: its velocity written, the others as they were");
    assert_eq!(undos(&s)[steps.len()..], ["note velocity"], "...in one step");
    assert_eq!(s.heads(), heads, "...the score where it was");
    let after = caps(&s.ops());
    assert!((after[1].1 - (foot - 110.0 * PER)).abs() < 1.5 && after.iter().map(|a| a.0).eq(bars.iter().map(|b| b.0)), "...its bar drawn at its new height");

    s.click(heads[0]);
    s.click_with(heads[2], LMB | CTRL);
    assert_eq!(selected(&s), [true, false, true, false], "two notes selected");
    let bars = caps(&s.ops());
    let (x, y) = (bars[2].0, bars[2].1 + 4.0);
    s.drag((x, y), (x, y + 50.0 * PER));
    assert_eq!(vels(&s), [1, 110, 70, 100], "dragged down by one: both down by as much, kept from 1; the others as they were");
    assert_eq!(undos(&s).iter().filter(|u| *u == "note velocity").count(), 2, "...one step");
    let bars = caps(&s.ops());
    let (x, y) = (bars[2].0, bars[2].1 + 4.0);
    s.drag((x, y), (x, y - 200.0 * PER));
    assert_eq!(vels(&s), [127, 110, 127, 100], "dragged up past the top: each kept at 127");

    // (a curve drawn across the lane, pressed where it has no bar: each note under it given its velocity there)
    s.click(heads[1]);
    let bars = caps(&s.ops());
    let (x1, x2) = (bars[0].0 - 6.0, bars[3].0 + 6.0);
    let (y1, y2) = (foot - 20.0 * PER, foot - 120.0 * PER);
    let n = undos(&s).len();
    let ops = s.drag_with((x1, y1), (x2, y2), LMB, |s| s.ops());
    let want: Vec<f64> = bars.iter().map(|b| (20.0 + 100.0 * (b.0 - x1) / (x2 - x1)).round()).collect();
    assert!(vels(&s).iter().zip(&want).all(|(v, w)| (*v as f64 - w).abs() <= 1.0), "a curve drawn: each note's velocity the curve's at its bar: {:?} {want:?}", vels(&s));
    assert_eq!(undos(&s)[n..], ["note velocity"], "...in one step");
    assert_eq!(selected(&s), [false, true, false, false], "...the selection as it was");
    let r = over_lane(&ops).expect("drawn again");
    let lines = ops.iter().filter(|o| o.is(Kind::Line) && o.x >= x1 - 1.0 && o.x2 <= x2 + 1.0 && o.y.min(o.y2) >= y2 - 1.0 && o.y.max(o.y2) <= y1 + 1.0).count();
    assert!(lines > 0 && r.1[..3] == [true; 3], "drawing: the curve drawn, the bars under it in the accent: {r:?} {lines}");
    let v = said(&ops, "Velocity");
    assert!(v.len() == 1 && (v[0].split(' ').nth(1).unwrap().parse::<f64>().unwrap() - 120.0).abs() <= 1.0, "...the velocity at the mouse by it: {v:?}");
    let before = vels(&s);
    s.click((x1, foot - 64.0 * PER));
    assert!(vels(&s) == before && undos(&s).len() == n + 1, "a click in the lane, not dragged: nothing written");

    for link in ["pull", "off"] {
        let u = opened(flute_of(&[40, 80, 120, 100]).setting("link", link));
        let ub = caps(&u.ops());
        u.drag((ub[1].0, ub[1].1 + 4.0), (ub[1].0, ub[1].1 - 30.0 * PER));
        u.drag((x1, y1), (x2, y2));
        assert!(vels(&u) == [40, 80, 120, 100] && !undos(&u).contains(&"note velocity".to_string()), "Link {link}: nothing written by a drag or a curve");
        assert_eq!(selected(&u), [false, true, false, false], "...the bar's note picked");
        let cap = format!("{}{}", link[..1].to_uppercase(), &link[1..]);
        assert!(u.texts().iter().any(|o| o.s.contains("Link is") && o.s.contains(&cap)), "...and it says why");
    }

    let t = Session::new(flute_of(&[40, 80, 120, 100]));
    t.idle(3);
    t.click((bars[1].0, bars[1].1 + 4.0));
    assert_eq!(selected(&t), [false; 4], "no lane: no note picked there");
}

#[test]
fn a_lane_on_a_folded_line() {
    let _one = alone();
    let vs: Vec<N> = [40, 80, 120, 100].iter().enumerate().map(|(i, &v)| n(i as i64 * Q, (i as i64 + 1) * Q, 72 + 2 * i as i32).vel(v)).collect();
    let f = opened(project(vec![track("Flute", vec![item(0.0, 8.0, &vs)]), track("Oboe", vec![item(0.0, 8.0, &[])]), track("Cello", vec![item(0.0, 8.0, &[n(0, 4 * Q, 48).vel(90)])])])
        .data("hide_staves", &format!("0:{}:0", guid(1))));
    let fb = caps(&f.ops());
    let (x, y) = (fb[1].0, fb[1].1 + 4.0);
    f.click((x, y));
    let ops = f.drag_with((x, y), (x, y - 30.0 * PER), LMB, |s| s.ops());
    let r = over_lane(&ops).expect("drawn again");
    assert!(r.0.len() == 4 && r.0.iter().zip(&fb).enumerate().all(|(k, (a, b))| k == 1 || ((a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01)),
            "folded: the lane drawn again once, each bar but the dragged one where the score has it: {:?} {fb:?}", r.0);
    let foot = ops.iter().filter(|o| is_bar(o)).map(|o| o.y + o.h).fold(f64::MIN, f64::max);
    let covers: Vec<&Op> = ops.iter().filter(|o| is_cover(o)).collect();
    assert!(!covers.is_empty() && covers.iter().all(|c| (c.y + 1.0 + 6.0 * SP - 0.6 * SP - foot).abs() < 0.6), "...its ground where the score's is");
    assert_eq!(vels(&f), [40, 110, 120, 100], "...written");
}

#[test]
fn a_section_s_barlines_through_the_lane() {
    let _one = alone();
    let vs: Vec<N> = [40, 80, 120, 100].iter().enumerate().map(|(i, &v)| n(i as i64 * Q, (i as i64 + 1) * Q, 72 + 2 * i as i32).vel(v)).collect();
    let g = opened(project(vec![track("Strings", vec![]), track("Violin", vec![item(0.0, 8.0, &vs)]).within(0), track("Viola", vec![item(0.0, 8.0, &[n(0, 4 * Q, 60).vel(90)])]).within(0)]));
    let ops = g.ops();
    let gb = caps(&ops);
    let top = ops.iter().find(|o| o.is(Kind::Rect) && (o.c[3] - 0.04).abs() < 1e-6 && (o.h - 6.0 * SP).abs() < 0.5).unwrap().y;
    let mut lines: Vec<f64> = ops.iter().filter(|o| o.is(Kind::Rect) && o.x > 90.0 && o.w < 6.0 && o.c[3] == 1.0 && o.y < top && o.y + o.h > top + 6.0 * SP).map(|o| (o.x * 100.0).round() / 100.0).collect();
    lines.dedup();
    assert!(lines.len() >= 2, "a section: its barlines through the lane: {lines:?}");
    let (x, y) = (gb[1].0, gb[1].1 + 4.0);
    g.click((x, y));
    let ops = g.drag_with((x, y), (x, y - 30.0 * PER), LMB, |s| s.ops());
    let at = ops.iter().position(is_cover).expect("drawn again");
    let mut over: Vec<f64> = ops[at..].iter().filter(|o| o.is(Kind::Rect) && o.c[3] == 1.0 && o.w < 6.0 && (o.h - 56.0).abs() < 0.5).map(|o| (o.x * 100.0).round() / 100.0).collect();
    over.sort_by(f64::total_cmp);
    over.dedup();
    let spans: Vec<(f64, f64)> = ops[at..].iter().filter(|o| is_cover(o)).map(|o| (o.x, o.x + o.w)).collect();
    let under: Vec<f64> = lines.iter().copied().filter(|x| spans.iter().any(|(a, b)| a - 0.01 <= *x && x <= b)).collect();
    assert!(under.len() >= 2 && over == under, "...still drawn there while it's edited, where they are: {over:?} {under:?}");
}

// ---- a controller's lane ----

/// CC11 on channel 1: 40 (held), 100 (towards the next), 60; CC1 and channel 2's CC11 not this lane's
fn cc_lane(link: Option<&str>) -> Session {
    let notes: Vec<N> = (0..8).map(|i| n(i * Q, (i + 1) * Q, 72 + 2 * (i % 4) as i32).vel(90)).collect();
    let ccs = [cc(0, 11, 40), C { shape: 1, ..cc(1920, 11, 100) }, cc(5760, 11, 60), cc(960, 1, 90), C { chan: 1, ..cc(2880, 11, 5) }];
    let mut p = project(vec![track("Flute", vec![item(0.0, 8.0, &notes).ccs(&ccs)])]);
    if let Some(l) = link { p = p.setting("link", l) }
    let s = Session::new(p);
    s.idle(3);
    s.tab("midi");                                                // (the MIDI tab: its pickers shown)
    s.act("midi_lane", json!({ "staff": 1 }));
    s.idle(2);
    s.act("lane_menu", json!({ "staff": 1, "picked": 6 }));       // (its menu: a heading, Velocity, CC1, CC2, CC7, CC11...)
    s.idle(3);
    s
}
/// a controller's events on a channel: (ppq, value, shape), in time order
fn events(s: &Session, num: i32, chan: i32) -> Vec<(i64, i32, i32)> { let mut v: Vec<_> = s.ccs_of(0, num).iter().filter(|c| c.chan == chan).map(|c| (c.t, c.v, c.shape)).collect(); v.sort(); v }
/// the lane: its foot (0's line), its points (centre x, y), its line's pieces
fn lane(ops: &[Op]) -> (f64, Vec<P>, usize) {
    let top = ops.iter().find(|o| o.is(Kind::Rect) && o.x > 90.0 && (o.c[3] - 0.04).abs() < 1e-6 && (o.h - 6.0 * SP).abs() < 0.5).expect("the lane's ground").y;
    let foot = top + 6.0 * SP - 0.6 * SP;
    let inside = |y: f64| top <= y && y <= top + 6.0 * SP;
    let mut dots: Vec<P> = ops.iter().filter(|o| o.is_music() && o.s == glyph::DOT && o.x > 90.0 && inside(o.base())).map(|o| (o.x + 0.25 * SP, o.base())).collect();
    dots.sort_by(|a, b| a.0.total_cmp(&b.0));
    // (its line's pieces: those sloping drawn as lines, those held as thin rects)
    let lines = ops.iter().filter(|o| o.is(Kind::Line) && o.x > 90.0 && inside(o.y.min(o.y2)) && inside(o.y.max(o.y2))).count()
        + ops.iter().filter(|o| o.is(Kind::Rect) && o.x > 90.0 && (o.c[3] - 0.7).abs() < 0.01 && inside(o.y)).count();
    (foot, dots, lines)
}

#[test]
fn a_controller_s_lane() {
    let _one = alone();
    let s = cc_lane(None);
    assert_eq!(s.track_data(0, "lane"), "cc:11", "the picker: CC11 shown in the lane, kept by its track");
    let (foot, dots, lines) = lane(&s.ops());
    assert_eq!(dots.len(), 3, "its points: channel 1's CC11, none of another controller's or channel's");
    assert_eq!(dots.iter().map(|d| ((foot - d.1) / PER).round()).collect::<Vec<_>>(), [40.0, 100.0, 60.0], "...each at its value");
    assert!(lines >= 4, "...a line through them: held, then towards the next, then held to the end: {lines}");
    assert_eq!(s.texts().iter().filter(|o| o.s.contains("CC11") && o.x < 300.0).map(|o| o.s.clone()).collect::<Vec<_>>(), ["CC11"], "its picker says what it shows");

    let (x, y) = dots[1];
    let n = undos(&s).len();
    let ops = s.drag_with((x, y), (x, y - 20.0 * PER), LMB, |s| s.ops());
    assert_eq!(said(&ops, "CC11 "), ["CC11 120 (+20)"], "dragging a point: its value by the mouse");
    assert_eq!(events(&s, 11, 0), [(0, 40, 0), (1920, 120, 1), (5760, 60, 0)], "let go: written, the others as they were");
    assert_eq!(undos(&s)[n..], ["CC11"], "...in one step");
    assert_eq!((events(&s, 1, 0), events(&s, 11, 1)), (vec![(960, 90, 0)], vec![(2880, 5, 0)]), "...another controller's and channel's untouched");
    let (foot, dots, _) = lane(&s.ops());
    assert_eq!(((foot - dots[1].1) / PER).round(), 120.0, "...drawn at its new value");

    // (a curve drawn from past the first point to before the last: the points under it in place of those)
    let (x1, x2) = (dots[0].0 + 12.0, dots[2].0 - 12.0);
    let n = undos(&s).len();
    let ops = s.drag_with((x1, foot - 20.0 * PER), (x2, foot - 110.0 * PER), LMB, |s| s.ops());
    let got = events(&s, 11, 0);
    let inner: Vec<_> = got.iter().copied().filter(|c| 0 < c.0 && c.0 < 5760).collect();
    assert!(!got.contains(&(1920, 120, 1)) && inner.len() >= 3 && inner.windows(2).all(|w| w[1].1 >= w[0].1) && (inner[0].1 - 20).abs() <= 3 && (inner.last().unwrap().1 - 110).abs() <= 3,
            "a curve drawn: the point under it gone, its own there, rising: {got:?}");
    assert!(inner[..inner.len() - 1].iter().all(|c| c.2 == 1) && inner.last().unwrap().2 == 0, "...towards each next, its last held: {inner:?}");
    assert!(got[0] == (0, 40, 0) && *got.last().unwrap() == (5760, 60, 0), "...the points outside it as they were");
    assert_eq!(undos(&s)[n..], ["CC11"], "...in one step");
    assert!(ops.iter().any(is_cover), "drawing: the lane drawn again over itself");
    let before = events(&s, 11, 0);
    s.click((x1, foot - 64.0 * PER));
    assert_eq!(events(&s, 11, 0), before, "a click, not dragged: nothing written");

    s.act("midi_lane", json!({ "staff": 1 }));
    s.idle(2);
    assert_eq!((s.track_data(0, "lane"), s.track_data(0, "lane_last")), (String::new(), "cc:11".into()), "closed: none open, what it showed kept");
    s.act("midi_lane", json!({ "staff": 1 }));
    s.idle(2);
    assert_eq!(s.track_data(0, "lane"), "cc:11", "opened again: CC11");

    let label = s.texts().into_iter().find(|o| o.s == "CC11" && o.x < 300.0).unwrap();
    s.win(|w| w.menu = Pick::At(2));
    s.click((label.x + 4.0, label.y + 4.0));
    s.win(|w| w.menu = Pick::None);
    let menu = s.win(|w| w.last_menu.clone());
    assert!(menu.contains("Velocity") && menu.contains("!CC11 Expression") && menu.contains("CC1 Modulation"), "its picker's menu: the velocities, the named controllers, CC11 ticked: {menu}");
    assert_eq!(s.track_data(0, "lane"), "velocity", "...Velocity picked: the lane shows them");
}

#[test]
fn a_controller_s_lane_in_pull() {
    let _one = alone();
    let u = cc_lane(Some("pull"));
    let (foot, dots, _) = lane(&u.ops());
    let (x, y) = dots[1];
    u.drag((x, y), (x, y - 20.0 * PER));
    u.drag((dots[0].0 + 12.0, foot - 20.0 * PER), (dots[2].0 - 12.0, foot - 110.0 * PER));
    assert_eq!(events(&u, 11, 0), [(0, 40, 0), (1920, 100, 1), (5760, 60, 0)], "Link Pull: nothing written by a point dragged or a curve");
    assert_eq!(u.texts().iter().filter(|o| o.s.contains("Link is Pull")).count(), 1, "...and it says why");
}
