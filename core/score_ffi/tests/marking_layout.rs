//! Markings take no room (page mode): adding one (a dynamic, a hairpin, a slur, an articulation, a technique text, a
//! fingering, a breath mark, a pedal, an arpeggio) never moves a staff, a line or a page, whichever staff it's on; a
//! marking's default distance from its notes; and what sticks out of a line (a tempo mark over it, a pedal under its
//! last staff) is drawn past the line's box, inside its clip, not cut off.
use crate::common;
use common::*;

const BAR: i64 = 9 * 4 * Q;                  // (bar 10's start: the markings' place)

/// 90 bars on 3 pages: the flute's quarter notes in the staff, the oboe's whole notes; their CCs and takes' data. Stems
/// of 3.5 spaces: the flute's reach past its staff, the dynamics under them
fn session(fl_ccs: &[C], ob_ccs: &[C], fl_data: Option<(&str, String)>) -> Session {
    let fl: Vec<N> = (0..90).flat_map(|b| (0..4).map(move |q| n(b * 4 * Q + q * Q, b * 4 * Q + (q + 1) * Q, 72 + (q % 3) as i32))).collect();
    let ob: Vec<N> = (0..90).map(|b| n(b * 4 * Q, (b + 1) * 4 * Q, 67)).collect();
    let mut f = item(0.0, 180.0, &fl).ccs(fl_ccs);
    if let Some((k, v)) = fl_data { f = f.data(k, &v) }
    let s = Session::new(project(vec![track("Flute", vec![f]), track("Oboe", vec![item(0.0, 180.0, &ob).ccs(ob_ccs)])])
        .setting("space", "5").setting("page", "1").setting("notation_lanes", "0").setting("stem_len", "3.5").size(1400.0, 1000.0));
    s.idle(4);
    s
}
#[derive(Debug, PartialEq)]
struct Placing { tops: Vec<f64>, height: f64, lines: Vec<(i64, i64, i64, f64)>, pages: i64, w10: f64 }
fn placed(s: &Session) -> (Placing, Vec<String>) {
    let (lay, pages) = (s.layout(), s.pages());
    let lines = list(&pages["systems"]).iter().map(|sy| (num(&sy["m1"]) as i64, num(&sy["m2"]) as i64, num(&sy["page"]) as i64, num(&sy["y"]))).collect();
    let mut marks: Vec<String> = s.marks(json!({})).iter().map(|m| format!("{}:{}", str_of(&m["kind"]), m["label"].as_str().map_or("nil".into(), String::from))).collect();
    marks.sort();
    (Placing { tops: list(&lay["staves"]).iter().map(|t| num(&t["top"])).collect(), height: num(&lay["height"]), lines, pages: num(&pages["count"]) as i64, w10: num(&lay["measures"][9]["w"]) }, marks)
}
fn custom(ppq: i64, pitch: i32, label: &str, class: &str) -> Option<(&'static str, String)> { Some(("custom_marks", format!("{ppq}.000|{pitch}||{label}|{class}"))) }

#[test]
fn markings_take_no_room() {
    let _one = alone();
    let (base, base_marks) = placed(&session(&[], &[], None));
    assert!(base.pages >= 2 && base.lines.len() > 4, "the plain score is on several pages: {}", base.pages);
    let cases: Vec<(&str, Vec<C>, Vec<C>, Option<(&str, String)>)> = vec![
        ("a dynamic (the flute's)", vec![cc(BAR, 11, 96)], vec![], None),
        ("a dynamic (the last staff's)", vec![], vec![cc(BAR, 11, 96)], None),
        ("a crescendo", vec![C { shape: 1, ..cc(BAR, 11, 64) }, cc(BAR + 2 * Q - 1, 11, 96)], vec![], None),
        ("a slur", vec![cc(BAR, 19, 1), cc(BAR + 2 * Q - 1, 19, 0)], vec![], None),
        ("a staccato", vec![cc(BAR - 1, 15, 3), cc(BAR + Q - 1, 15, 0)], vec![], None),
        ("an accent", vec![cc(BAR - 1, 25, 8), cc(BAR + Q - 1, 25, 0)], vec![], None),
        ("a technique text (flz.)", vec![cc(BAR, 18, 17)], vec![], None),
        ("a fingering", vec![], vec![], custom(BAR, 72, "3", "fingering")),
        ("a breath mark", vec![], vec![], custom(BAR, 72, ",", "breath")),
        ("a tempo text (Allegro)", vec![], vec![], custom(BAR, 72, "Allegro", "tempo")),
        ("a pedal (the last staff's)", vec![], vec![cc(BAR, 64, 127), cc(BAR + 3 * Q, 64, 0)], None),
        ("an arpeggio", vec![], vec![], Some(("ornament", format!("{BAR}:ar:0:0")))),
    ];
    for (what, fl, ob, data) in cases {
        let (got, mut marks) = placed(&session(&fl, &ob, data));
        for m in &base_marks { if let Some(i) = marks.iter().position(|x| x == m) { marks.remove(i); } }
        assert!(!marks.is_empty(), "{what} is there");
        assert!(got.tops == base.tops && near(got.height, base.height) && got.pages == base.pages && got.lines == base.lines && near(got.w10, base.w10),
                "{what} moves no staff, line or page (nor its bar's width): {got:?} {base:?}");
    }
}

/// (60% of what it was) the flute's stems down reaching 1.5 spaces under its staff: its technique text 1.3
/// over the staff (its box 0.4 under the baseline), its f 1.7 under the stems (its box 2.05 over the baseline)
#[test]
fn a_marking_s_distance_from_its_notes() {
    let _one = alone();
    let s = session(&[cc(BAR, 11, 96), cc(BAR, 18, 17)], &[], None);
    let top = num(&s.layout()["staves"][0]["top"]);
    let of = |k: &str| s.marks(json!({ "staff": 1 })).into_iter().find(|m| m["kind"] == k).map(|m| (num(&m["y1"]), num(&m["y2"]))).unwrap_or_else(|| panic!("no {k}"));
    assert!(near(top - 1.3 + 0.4, of("text").1), "the technique text's baseline 1.3 spaces over the staff: {top} {:?}", of("text"));
    assert!(near(top + 4.0 + 1.5 + 1.7 - 2.05, of("dyn").0), "the dynamic's baseline 1.7 spaces under the stems: {top} {:?}", of("dyn"));
}

#[test]
fn what_sticks_out_of_a_line() {
    let _one = alone();
    let s = session(&[], &[cc(0, 11, 96), cc(0, 64, 127), cc(3 * Q, 64, 0)], None);
    let first = s.sent().into_iter().next().expect("a line sent");
    let pages = s.pages();
    let h = pages["systems"][0]["h"].as_f64().unwrap_or_else(|| num(&s.layout()["height"])) * num(&pages["space"]);
    let clip = first.numbers("K").into_iter().next().expect("its clip");
    let ys: Vec<f64> = first.records().iter().filter(|r| (r[0] == "T" || r[0] == "E") && r.len() >= 7).map(|r| r[6].parse().unwrap()).collect();
    let (above, below): (Vec<f64>, Vec<f64>) = (ys.iter().copied().filter(|y| *y < 0.0).collect(), ys.iter().copied().filter(|y| *y > h).collect());
    assert!(clip[1] < -5.0 && clip[1] + clip[3] > h + 5.0, "the first line's clip reaches past its box above and below: {clip:?} {h}");
    assert!(!above.is_empty() && above.iter().all(|y| clip[1] < *y), "the opening tempo mark drawn over the line, inside its clip: {above:?}");
    assert!(!below.is_empty() && below.iter().all(|y| *y < clip[1] + clip[3]), "a pedal under the last staff's dynamics drawn under the line, inside its clip: {below:?}");
}
