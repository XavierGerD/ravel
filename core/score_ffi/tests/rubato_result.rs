//! A recorded rubato's result (ROADMAP 34): made closer to the playing or smoother from its banner, its tempo's curve
//! drawn over the bars, the notes given the recording's fine timing and velocities, the score as written.
mod common;
use common::*;

const PITCHES: [i32; 8] = [72, 74, 76, 77, 79, 81, 83, 84];

fn act(s: &Session, name: &str, facts: Value) -> Vec<String> { let n = s.undo().len(); s.act(name, facts); s.idle(2); s.undo()[n..].to_vec() }
fn spread(s: &Session) -> f64 { let all: Vec<f64> = (0..8).map(|b| s.qpm(b as f64)).collect(); all.iter().cloned().fold(f64::MIN, f64::max) / all.iter().cloned().fold(f64::MAX, f64::min) }
fn flute(s: &Session) -> Vec<(i64, i32)> { let mut v: Vec<(i64, i32)> = s.notes_of(0).iter().map(|n| (n.s, n.vel)).collect(); v.sort(); v }
/// the tempi written beside the curve
fn curve(s: &Session) -> Vec<String> { s.texts().into_iter().map(|o| o.s).filter(|t| t.parse::<i64>().is_ok_and(|v| (60..=200).contains(&v))).collect() }

#[test]
fn a_recorded_rubato() {
    let _one = alone();
    // (two bars of eighths played on a spare track: every other beat rushed, the off-beats 15 ms late, louder and louder)
    let (mut t, mut played) = (0.0, vec![]);
    for beat in 0..8 {
        let lasts = if beat % 2 == 1 { 0.5 } else { 0.65 };
        for (k, at) in [t, t + lasts / 2.0 + 0.015].into_iter().enumerate() {
            let i = 2 * beat + k;
            let a = (at * 1920.0_f64).round() as i64;
            played.push(n(a, a + 200, PITCHES[i % 8]).vel(40 + 4 * i as i32));
        }
        t += lasts;
    }
    let notes: Vec<N> = (0..16).map(|k| n(k * 480, (k + 1) * 480, PITCHES[k as usize % 8]).vel(100)).collect();
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 8.0, &notes)]), track("Take", vec![item(0.0, 8.0, &played)])]).setting("page", "1"));
    s.idle(3);
    let take = s.h.items(s.track(1)).unwrap()[0].id;
    *s.daw.selected.borrow_mut() = vec![take];
    s.idle(1);
    let was = flute(&s);
    let heads = s.heads().len();
    let got = act(&s, "rubato_take", json!({ "q1": 0, "q2": 8 }));
    assert!(got == ["recorded rubato"] && spread(&s) > 1.1, "the take's tempo written, the result shown: {got:?} {}", spread(&s));
    let q: Vec<f64> = (0..8).map(|b| s.qpm(b as f64)).collect();
    let (lo, hi) = (q.iter().cloned().fold(f64::MAX, f64::min), q.iter().cloned().fold(f64::MIN, f64::max));
    let c = curve(&s);
    assert!(c.contains(&format!("{lo:.0}")) && c.contains(&format!("{hi:.0}")), "its curve over the bars: its slowest and fastest beats: {lo} {hi} {c:?}");
    let got = act(&s, "rubato_smooth", json!({ "by": -1 }));
    let closest = spread(&s);
    assert!(got == ["recorded rubato"] && (closest - 1.3).abs() < 0.02, "closer: every beat as it was played: {got:?} {closest}");
    assert_eq!(act(&s, "rubato_smooth", json!({ "by": -1 })), Vec::<String>::new(), "...no closer than that");
    let smooth: Vec<f64> = (0..4).map(|_| { act(&s, "rubato_smooth", json!({ "by": 1 })); spread(&s) }).collect();
    assert!(closest > smooth[0] && smooth.windows(2).all(|w| w[0] > w[1]) && smooth[3] < 1.06, "smoother, a step at a time: {smooth:?}");
    let whole = s.h.qn_time(8.0).unwrap();
    assert!((whole - t).abs() < 0.04, "...as long as it was played: {whole} {t}");
    assert_eq!(flute(&s), was, "the notes still where they were");

    for _ in 0..3 { act(&s, "rubato_smooth", json!({ "by": -1 })); }
    let got = act(&s, "rubato_timing", json!({}));
    let now = flute(&s);
    let late: Vec<i64> = was.iter().zip(&now).map(|(a, b)| b.0 - a.0).collect();
    assert!(got == ["recorded timing"] && late.iter().step_by(2).max().unwrap() <= &1 && late[1..15].iter().step_by(2).all(|x| 15 < *x && *x < 45),
            "their timing taken: one step, the off-beats late, the beats on time: {got:?} {late:?}");
    assert_eq!(now.iter().map(|n| n.1).collect::<Vec<_>>(), (0..16).map(|i| 40 + 4 * i).collect::<Vec<_>>(), "...and their velocities");
    assert_eq!(s.heads().len(), heads, "...the score as written");
    let got = act(&s, "rubato_smooth", json!({ "by": 1 }));
    let late: Vec<i64> = was.iter().zip(flute(&s)).map(|(a, b)| b.0 - a.0).collect();
    assert!(got == ["recorded rubato"] && late[1..15].iter().step_by(2).all(|x| *x > 5), "smoother after it: one step, the timing kept with it: {late:?}");
    s.keys(&[26]);
    s.idle(2);
    assert_eq!(flute(&s), now, "undone: as it was before");
    s.keys(&[ESC]);
    s.idle(2);
    assert!(curve(&s).is_empty(), "kept (Esc): no curve");
}
