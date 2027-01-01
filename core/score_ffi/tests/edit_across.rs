//! Notes, slurs and beams across a piano's staves, on lines with more or less room; bar numbers; how close a line dragged may come;
//! a bar selected on both staves from between them.
use crate::common;
use common::draw::{Kind, Op, Sent};
use common::edit::*;
use common::*;

const TOP: f64 = f64::MAX;
fn piano(rh: Item, lh: &[N]) -> Project { project(vec![track("Piano", vec![]), track("R.H.", vec![rh]).within(0), track("L.H.", vec![item(0.0, rh_len(lh), lh)]).within(0)]) }
fn rh_len(l: &[N]) -> f64 { l.iter().map(|n| n.e).max().unwrap_or(0) as f64 / (2.0 * Q as f64) }
/// 12 bars: four 16ths (the first two across, on bar 1) and a note, over a note
fn twelve_bars(gap: i32, slur: bool) -> Project {
    let (mut rh, mut lh) = (vec![], vec![]);
    for b in 0..12i64 {
        let at = b * 4 * Q;
        rh.extend((0i64..).zip([55, 60, 64, 67]).map(|(k, p)| n(at + k * 240, at + (k + 1) * 240, p)));
        rh.push(n(at + Q, at + 4 * Q, 72));
        lh.push(n(at + Q, at + 4 * Q, 48));
    }
    piano(item(0.0, 24.0, &rh).data("cross", "0:1 240:1").ccs(if slur { &[C { t: 0, cc: 19, v: 127, shape: 0, chan: 0 }, C { t: 1919, cc: 19, v: 0, shape: 0, chan: 0 }] } else { &[] }), &lh)
        .data("line_gaps", &format!("0:{}:0={gap};", guid(2)))
}
/// a curve's point at t
fn bez(p: &[f64], t: f64) -> P { let u = 1.0 - t; let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t]; ((0..4).map(|i| k[i] * p[2 * i]).sum(), (0..4).map(|i| k[i] * p[2 * i + 1]).sum()) }
/// its height at x
fn bez_y(p: &[f64], x: f64) -> f64 { let (mut lo, mut hi) = (0.0, 1.0); for _ in 0..40 { let t = (lo + hi) / 2.0; if bez(p, t).0 < x { lo = t } else { hi = t } } bez(p, lo).1 }
fn apex(p: &[f64]) -> f64 { (0..=100).map(|i| bez(p, i as f64 / 100.0).1).fold(TOP, f64::min) }
fn curve(m: &Value) -> Vec<f64> { list(&m["curve"]["pts"]).iter().map(num).collect() }

both! {
fn a_slur_from_a_note_across() {
    let s = edit(piano(item(0.0, 8.0, &[n(0, 240, 55), n(240, 480, 60), n(480, 720, 64), n(720, 960, 67), n(960, 4 * Q, 72)]).data("cross", "0:1 240:1"), &[n(Q, 4 * Q, 48)]));
    let at = |t: i64, p: i32| s.hit_center(&s.hit(t, p));
    s.click(at(0, 55));
    s.click_with(at(720, 67), LMB | SHIFT);
    s.typed("s");
    s.idle(2);
    let m = s.marks_of("slur")[0].clone();
    let p = curve(&m);
    assert!(!m["curve"]["fold"].is_null(), "marked as across the staves: {m}");
    // (a chord's top: its head, its stem's end)
    let top = |t: i64, pitch: i32| { let h = s.hit(t, pitch); let y = (num(&h["y1"]) + num(&h["y2"])) / 2.0 - 0.9; if h["ev"]["stem"] == "up" { y.min(num(&h["ev"]["tip"]) - 0.5) } else { y } };
    assert!((p[1] - top(0, 55)).abs() < 0.05 && (p[7] - top(720, 67)).abs() < 0.05, "its ends just clear of their notes as drawn: {p:?}");
    for (t, pitch) in [(240, 60), (480, 64)] { let h = s.hit(t, pitch); let x = h["ev"]["stem_x"].as_f64().unwrap_or(num(&h["ev"]["x"])); assert!(bez_y(&p, x) <= top(t, pitch) + 0.05, "over {pitch}") }
    let high = [(240, 60), (480, 64), (720, 67)].map(|(t, p)| top(t, p)).into_iter().fold(TOP, f64::min);
    assert!(apex(&p) < p[1].min(p[7]) - 0.3 && apex(&p) > high - 2.0, "an arch, no taller than it takes: {} {high} {p:?}", apex(&p));
}

fn a_slur_over_rising_notes() {
    let mut v = vec![n(0, 240, 57), n(0, 240, 60), n(2 * Q, 4 * Q, 72)];
    v.extend((1i64..).zip([74, 76, 77, 79, 81]).map(|(k, p)| n(k * 240, (k + 1) * 240, p)));
    let s = edit(piano(item(0.0, 8.0, &v).data("cross", "0:1").ccs(&[cc(0, 19, 127), cc(1439, 19, 0)]), &[n(0, 4 * Q, 43)]));
    let p = curve(&s.marks_of("slur")[0]);
    let tops: Vec<(f64, f64, f64)> = s.find(json!({})).iter().filter(|h| (1.0..=1200.0).contains(&num(&h["ev"]["tick"]))).map(|h| { let x = num(&h["ev"]["x"]); (x - 0.1, x + num(&h["ev"]["hw"]) + 0.1, num(&h["y1"])) }).collect();
    assert_eq!(tops.len(), 5);
    let high = tops.iter().map(|t| t.2).fold(TOP, f64::min);
    assert!(tops.iter().all(|t| [t.0, t.1].iter().all(|&x| x <= p[0] || x >= p[6] || bez_y(&p, x) < t.2)), "clear of them all: {p:?} {tops:?}");
    assert!(apex(&p) > high - 2.0 && apex(&p) < high, "its top within 2 spaces: {} {high}", apex(&p));
}

fn a_slur_on_a_line_given_room() {
    let s = edit(twelve_bars(8, true));
    let sp = s.space();
    let m = s.marks_of("slur")[0].clone();
    s.select_mark(&m);
    s.idle(1);
    let (p, pl) = (curve(&m), s.placed());
    let sy = pl.systems()[0].clone();
    let r = pl.system_rect(&sy);
    // (the slurs drawn, as the middles of their bands: the line's own, the selected one over it)
    let mut curves: Vec<Vec<P>> = vec![];
    for q in s.ops().iter().filter(|o| o.is(Kind::Tri) && o.pts.len() == 8).map(|o| &o.pts) {
        let (a, b) = (((q[0] + q[6]) / 2.0, (q[1] + q[7]) / 2.0), ((q[2] + q[4]) / 2.0, (q[3] + q[5]) / 2.0));
        match curves.last_mut() { Some(c) if (c[c.len() - 1].0 - a.0).hypot(c[c.len() - 1].1 - a.1) < 1e-3 => c.push(b), _ => curves.push(vec![a, b]) }
    }
    let x0 = r.4 + p[0] * sp;
    curves.retain(|c| c.len() >= 12 && (c[0].0 - x0).abs() < 0.2 * sp);
    assert_eq!(curves.len(), 2, "the line's and the overlay's");
    let y_at = |c: &[P], x: f64| c.windows(2).find(|w| w[0].0 <= x && x <= w[1].0).map_or(TOP, |w| w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / (w[1].0 - w[0].0));
    let c = &curves[0];
    let last = curves[1].len() - 1;
    assert!(curves[1][1..last].iter().all(|q| (y_at(c, q.0) - q.1).abs() < 0.05 * sp), "the selected one's, the same curve");
    let heads: Vec<P> = s.find(json!({})).iter().filter(|h| (1.0..1920.0).contains(&num(&h["ev"]["tick"])) && num(&h["ev"]["tick"]) < 960.0).map(|h| s.hit_center(h)).collect();
    assert!(heads.len() == 3 && heads.iter().filter(|h| h.0 > c[0].0 && h.0 < c[c.len() - 1].0).all(|h| y_at(c, h.0) < h.1 - 0.5 * sp), "over every head: {heads:?} {c:?}");
    // clicked where it's farthest from the curve as laid out, moved with either staff
    s.keys(&[ESC]);
    assert_eq!(s.picked(), "");
    let dy: Vec<f64> = (1..=2).filter_map(|i| pl.staff_dy(&sy, i)).collect();
    let off = |q: &P| dy.iter().flat_map(|d| (0..=64).map(move |j| (j as f64 / 64.0, *d))).map(|(t, d)| { let b = bez(&p, t); (r.4 + b.0 * sp - q.0).hypot(r.5 + (b.1 - d) * sp - q.1) }).fold(TOP, f64::min);
    let spot = c[2..c.len() - 2].iter().max_by(|a, b| off(a).total_cmp(&off(b))).unwrap();
    assert!(off(spot) > 0.7 * sp, "{}", off(spot));
    s.click(*spot);
    assert_eq!(s.picked(), "slur");
}

fn a_beam_on_a_line_made_closer() {
    let s = edit(twelve_bars(-3, false));
    let sp = s.space();
    let m = s.marks_of("beam").into_iter().find(|m| m["tick"] == 0).expect("bar 1's beam");
    let hit: Vec<f64> = list(&m["hit"]).iter().map(num).collect();
    let laid = s.placed().mark_screen(&m, (hit[0] + hit[2]) / 2.0, (hit[1] + hit[3]) / 2.0);
    // (as drawn: the slanted shape around there)
    let mid = |o: &Op| ((o.pts[0] + o.pts[2] + o.pts[4] + o.pts[6]) / 4.0, (o.pts[1] + o.pts[3] + o.pts[5] + o.pts[7]) / 4.0);
    let b = s.shapes().iter().filter(|o| o.pts.len() == 8 && (o.pts[2] - o.pts[0]).abs() > 2.0 * sp).map(mid).filter(|c| (c.0 - laid.0).abs() < 2.0).min_by(|a, b| (a.1 - laid.1).abs().total_cmp(&(b.1 - laid.1).abs())).expect("its beam drawn");
    assert!((b.1 - laid.1).abs() > 0.7 * sp, "not where its staff alone would have it: {b:?} {laid:?}");
    s.click(b);
    assert_eq!(s.picked(), "beam");
}

fn copied_notes_stay_across() {
    let s = edit(piano(item(0.0, 8.0, &[n(0, 240, 55), n(240, 480, 60), n(480, 720, 64), n(720, 960, 67), n(960, 4 * Q, 72), n(12000, 12240, 62)]).data("cross", "0:1 240:1 12000:1"), &[n(0, 4 * Q, 48)]));
    let bar = |b: usize| s.click(s.bar_point_at(b, 0.9, 1, 1.5));
    bar(1);
    s.typed("r");
    assert_eq!(s.clip_data(1, 0, "cross"), "0:1 12000:1 240:1 3840:1 4080:1", "bar 1 repeated");
    s.keys(&[ESC]);
    bar(1);
    s.keys(&[COPY]);
    bar(4);
    s.keys(&[PASTE]);
    assert_eq!(s.clip_data(1, 0, "cross"), "0:1 11520:1 11760:1 240:1 3840:1 4080:1", "pasted: one over a note across isn't, when the copy's isn't");
}

// ---- bar numbers ----

fn which_bars_are_numbered() {
    let s = edit(flute(48.0, &run_of(0, 96, |i| 72 + i % 5)));
    let shown = |mode: &str| {
        s.h.project_set_bytes("ScoreEditor", "bar_numbers", mode.as_bytes());
        s.idle(3);
        let mut v: Vec<i64> = s.marks_of("barnum").iter().map(|m| str_of(&m["name"]).parse().unwrap()).collect();
        v.sort();
        v
    };
    let sys = list(&s.pages()["systems"]);
    let int = |v: &Value| num(v) as i64;
    assert_eq!(shown(""), (2..=int(&sys.last().unwrap()["m2"])).collect::<Vec<_>>(), "every one but the first");
    assert!(sys.len() > 1);
    assert_eq!(shown("system"), sys[1..].iter().map(|l| int(&l["m1"])).collect::<Vec<_>>(), "each line's first");
    assert!(shown("none").is_empty());
}

fn bar_numbers_dragged() {
    let s = edit(scale());
    let y = || num(&s.marks_of("barnum")[0]["y1"]);
    let (was, at) = (y(), s.mark_center(&s.marks_of("barnum")[0]));
    s.click(at);
    s.drag(at, (at.0, at.1 - 2.0 * s.space()));
    assert_eq!((s.data("bar_numbers_dy").as_str(), s.last_undo().as_str()), ("-2", "move bar numbers"));
    assert!(near(y(), was - 2.0));
    s.click(s.mark_center(&s.marks_of("barnum")[0]));
    s.keys(&[DELETE]);
    assert!(near(y(), was), "deleted: back");
}

fn bar_numbers_over_a_hidden_staff() {
    let of = |from: i64, p: i64| run_of(from, 96, |i| p + i % 5);
    let s = edit(project(vec![track("Flute", vec![item(0.0, 48.0, &of(40, 72))]), track("Oboe", vec![item(0.0, 48.0, &of(0, 69))]), track("Clarinet", vec![item(0.0, 48.0, &of(0, 67))])])
        .data("hide_staves", &format!("0:{}:0", guid(0))));
    // (a line's first number: how far over the line's first shown staff, its staff, where it's drawn, its height)
    let at = |sy: &Value| {
        let first = if place::hidden(sy).contains(&1) { 2 } else { 1 };
        let m = s.marks_of("barnum").into_iter().find(|m| { let b: f64 = str_of(&m["name"]).parse().unwrap(); b > num(&sy["m1"]) && b <= num(&sy["m2"]) }).unwrap();
        let (pl, c) = (s.placed(), s.mark_center(&m));
        let top = pl.system_rect(sy).5 + (num(&s.layout()["staves"][first - 1]["top"]) - pl.staff_dy(sy, first).unwrap()) * pl.sp;
        (top - c.1, first, num(&m["staff"]) as usize, c, num(&m["y1"]))
    };
    let both = || { let l = list(&s.pages()["systems"]); [at(&l[0]), at(l.last().unwrap())] };
    let was = both();
    assert_eq!((was[0].1, was[0].2), (2, 2), "the first staff hidden: over the second");
    assert!((was[0].0 - was[1].0).abs() < 0.01, "as far over it as on a full line: {was:?}");
    let c = was[0].3;
    s.click(c);
    assert_eq!(s.picked(), "barnum");
    s.drag(c, (c.0, c.1 - 2.0 * s.space()));
    let now = both();
    assert!((0..2).all(|i| near(now[i].4, was[i].4 - 2.0)), "every one: {was:?} {now:?}");
}
}

// ---- how close ----

/// a line's ink: for each millimetre across, the highest and lowest y anything is drawn at (mm)
fn ink(l: &Sent) -> std::collections::BTreeMap<i64, (f64, f64)> {
    let mut cols = std::collections::BTreeMap::new();
    let mut clips = vec![[-1e9, -1e9, 1e9, 1e9]];
    let mut white = false;
    for r in l.records() {
        let v: Vec<f64> = r[1..].iter().filter_map(|x| x.parse().ok()).collect();
        let c = *clips.last().unwrap();
        // (a box from x1 to x2, y1 to y2, within the clip)
        let mut put = |x1: f64, x2: f64, y1: f64, y2: f64| {
            let (x1, x2, y1, y2) = (x1.max(c[0]), x2.min(c[2]), y1.max(c[1]), y2.min(c[3]));
            if x1 > x2 || y1 > y2 { return }
            for k in x1.floor() as i64..=x2.floor() as i64 { let e = cols.entry(k).or_insert((y1, y2)); *e = (e.0.min(y1), e.1.max(y2)) }
        };
        let seg = |put: &mut dyn FnMut(f64, f64, f64, f64), a: P, b: P| {
            let n = ((b.0 - a.0).abs() / 0.5).ceil().max(1.0) as usize;
            for i in 0..=n { let t = i as f64 / n as f64; let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t); put(x, x, y, y) }
        };
        match r[0] {
            "K" => clips.push([c[0].max(v[0]), c[1].max(v[1]), c[2].min(v[0] + v[2]), c[3].min(v[1] + v[3])]),
            "U" => if clips.len() > 1 { clips.pop(); },
            "C" => white = v[..3] == [1.0; 3],
            _ if white => {}
            "R" => put(v[0], v[0] + v[2], v[1], v[1] + v[3]),
            "L" => seg(&mut put, (v[0], v[1]), (v[2], v[3])),
            "G" => { let p: Vec<P> = v[1..].chunks(2).map(|q| (q[0], q[1])).collect(); for i in 0..p.len() { seg(&mut put, p[i], p[(i + 1) % p.len()]) } }
            "E" if r[1] == "Leland" => {
                let (em, mut x, y) = (r[2].parse::<f64>().unwrap(), r[5].parse::<f64>().unwrap(), r[6].parse::<f64>().unwrap());
                for ch in draw::unhex(r[7]).chars() {
                    let u = em / 4.0;
                    let Some(g) = score_core::glyphs::by_cp(ch as u32) else { put(x, x + em * 0.6, y - em * 0.8, y + em * 0.25); x += em * 0.6; continue };
                    put(x + g.x0 * u, x + g.x1 * u, y - g.y1 * u, y - g.y0 * u);
                    x += g.adv * u;
                }
            }
            // (words: about as wide as their letters)
            "E" | "T" => {
                let (em, x, y, len) = (r[2].parse::<f64>().unwrap(), r[5].parse::<f64>().unwrap(), r[6].parse::<f64>().unwrap(), draw::unhex(r[7]).chars().count().max(1) as f64);
                if r[0] == "E" { put(x, x + em * 0.6 * len, y - em * 0.8, y + em * 0.25) } else { put(x, x + em * 0.55 * len, y, y + em) }
            }
            _ => {}
        }
    }
    cols
}

#[test]
fn a_line_dragged_far_up() {
    let _one = alone();
    let s = Session::new(flute(48.0, &run_of(0, 96, |i| 64 + (i * 3) % 17)));
    s.idle(3);
    // (the room between two lines' tops in spaces, the least between their ink in mm)
    let now = || {
        let (l, pg) = (s.sent(), s.pages());
        let (a, b) = (ink(&l[0]), ink(&l[1]));
        assert_eq!(l[0].page, l[1].page);
        let clear = a.iter().filter_map(|(c, e)| b.get(c).map(|f| (l[1].y + f.0) - (l[0].y + e.1))).fold(TOP, f64::min);
        (num(&pg["systems"][1]["y"]) - num(&pg["systems"][0]["y"]), clear, pg["systems"][0]["h"].as_f64().unwrap_or_else(|| num(&s.layout()["height"])))
    };
    let was = now();
    assert!(was.1 > 0.5, "{was:?}");
    let h: Vec<P> = { let first = num(&s.pages()["systems"][1]["m1"]) as i64; s.find(json!({})).iter().filter(|h| num(&h["ev"]["tick"]) as i64 / (4 * Q) == first - 1).map(|h| s.hit_center(h)).collect() };
    let at = ((h[0].0 + h[1].0) / 2.0, s.staff_spot(2, 1).1);
    s.click(at);
    s.drag(at, (at.0, at.1 - 40.0 * s.space()));
    let to = now();
    assert!((-1e-6..0.05).contains(&to.1), "stopped where their notes meet: {was:?} {to:?}");
    assert!(to.0 < to.2, "closer than their boxes: {to:?}");
}

/// a click between a piano's two staves selects the bar on both, as one grand staff (one track) and as a folder's
/// two hands; on a staff, that staff's bar only; Shift+click between them, the passage on both up to that bar
#[test]
fn a_bar_selected_between_the_staves() {
    let _one = alone();
    let quarters = |p: i32| -> Vec<N> { (0..12).map(|i| n(i * Q, (i + 1) * Q, p)).collect() };
    let bar = |b: i64| -> Vec<i64> { (4 * (b - 1)..4 * b).map(|i| i * Q).collect() };
    let one = project(vec![track("Piano", vec![item(0.0, 6.0, &[quarters(72), quarters(43)].concat())])]);
    let two = piano(item(0.0, 6.0, &quarters(72)), &quarters(43));
    for (name, p, rh, lh) in [("a grand staff", one, 0, 0), ("two hands", two, 1, 2)] {
        let s = Session::new(p.setting("page", "1"));
        s.idle(2);
        let (t1, t2) = { let l = s.layout(); (num(&l["staves"][0]["top"]), num(&l["staves"][1]["top"])) };
        assert!(t2 - t1 > 5.0, "{name}: two staves, room between them: {t1} {t2}");
        let gap = (t2 - t1 - 4.0) / 2.0 + 4.0;          // (below the upper staff's top line)
        let both = |b: i64| if rh == lh { let mut v = [bar(b), bar(b)].concat(); v.sort(); (v, vec![]) } else { (bar(b), bar(b)) };
        let sel = |s: &Session| if rh == lh { (s.selected(rh), vec![]) } else { (s.selected(rh), s.selected(lh)) };
        s.click(s.bar_point_at(2, 0.5, 1, gap));
        assert_eq!(sel(&s), both(2), "{name}: bar 2 on both staves");
        s.click(s.bar_point_at(2, 0.5, 1, 2.0));
        assert_eq!(sel(&s), (bar(2), vec![]), "{name}: on the upper staff, its bar only");
        s.click(s.bar_point_at(1, 0.5, 1, gap));
        s.click_with(s.bar_point_at(3, 0.5, 1, gap), LMB | SHIFT);
        let (a, b) = both(1);
        let (c, d) = both(2);
        let (e, f) = both(3);
        let mut all = [a, c, e].concat(); all.sort();
        let mut low = [b, d, f].concat(); low.sort();
        assert_eq!(sel(&s), (all, low), "{name}: Shift+click between them, bars 1 to 3 on both");
    }
}

/// a click past a line's last barline, on a staff or between a grand staff's: nothing, not the next line's first bar
#[test]
fn nothing_selected_past_a_line_s_end() {
    let _one = alone();
    let quarters = |p: i32| -> Vec<N> { (0..64).map(|i| n(i * Q, (i + 1) * Q, p)).collect() };
    let s = Session::new(project(vec![track("Piano", vec![item(0.0, 32.0, &[quarters(72), quarters(43)].concat())])]).setting("page", "1"));
    s.idle(3);
    let last = num(&s.pages()["systems"][0]["m2"]) as usize;
    let (t1, t2) = { let l = s.layout(); (num(&l["staves"][0]["top"]), num(&l["staves"][1]["top"])) };
    for dy in [2.0, (t2 - t1 + 4.0) / 2.0] {
        let (x, y) = s.bar_point_at(last, 0.999, 1, dy);       // (its end: where the next line's first bar starts across)
        s.act("deselect", json!({}));
        s.click((x + 0.6 * s.space(), y));                  // (past the barline's reach, in the margin)
        assert!(s.selected(0).is_empty() && s.st()["sel_barline"].is_null(), "{dy} under the top line, just past bar {last}: nothing selected: {:?}", s.selected(0));
    }
}
