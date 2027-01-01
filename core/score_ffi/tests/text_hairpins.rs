//! Hairpins written as text: a crescendo or diminuendo drawn as "cresc." / "decresc." (italic, on the dynamics'
//! baseline, after a dynamic at its start) in place of the wedge, its playback (the CC11 ramp) the same. Kept per
//! hairpin with its track (ScoreEditor.pins_text: where it starts, in QN; a keyboard's hands: any hand's). Made from the
//! note menu, switched from the hairpin's right-click menu; a hairpin made again as a wedge, or deleted, is no longer
//! text; copied with its notes. Its playback: one linear ramp on to the next dynamic, the notes' velocities along it; a
//! marking there that doesn't go its way a slip, one level on by the last note before it.
use crate::common;
use common::edit::{edit, COPY, CTRL_E, PASTE};
use common::*;

const BAR: i64 = 4 * 4 * Q;                  // (bar 5's start: the markings' place)
const P1: i64 = BAR - 1;                     // (a dynamic sits a tick before its note)
const P24: i64 = BAR + 7 * Q - 1;
const P25: i64 = BAR + 8 * Q - 1;

/// a place in QN as the track keeps it ("%.10g")
fn qn(t: i64) -> String {
    let v = t as f64 / Q as f64;
    let whole = if v == 0.0 { 1 } else { v.abs().log10().floor() as i32 + 1 };
    let s = format!("{v:.*}", (10 - whole).max(0) as usize);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}
/// 12 bars of the flute's quarter notes (page mode), its CC points, its hairpins kept as text
fn session(ccs: &[C], pins: Option<String>) -> Session { session_on(ccs, pins, true) }
/// ...with the notation lanes or without (the notes' velocities then follow the dynamics: no profile renders them)
fn session_on(ccs: &[C], pins: Option<String>, lanes: bool) -> Session {
    let fl: Vec<N> = (0..12).flat_map(|b| (0..4).map(move |q| n(b * 4 * Q + q * Q, b * 4 * Q + (q + 1) * Q, 72 + (q % 3) as i32))).collect();
    let mut t = track("Flute", vec![item(0.0, 24.0, &fl).ccs(ccs)]);
    if let Some(p) = pins { t = t.data("pins_text", &p) }
    let mut p = project(vec![t]).setting("space", "5").setting("page", "1").size(1400.0, 1000.0);
    if !lanes { p = p.setting("notation_lanes", "0") }
    let s = edit(p);
    s.idle(4);
    s
}
fn ramp() -> Vec<C> { vec![C { shape: 1, ..cc(BAR, 11, 49) }, cc(BAR + 2 * Q - 1, 11, 80)] }
/// the hairpins' words drawn in the score
fn drawn_texts(s: &Session) -> Vec<String> { s.idle(1); s.texts().into_iter().filter(|o| !o.over && o.s.contains("cresc")).map(|o| o.s).collect() }
fn pins(s: &Session) -> Vec<Value> { let mut v = s.marks_of("pin"); v.sort_by(|a, b| num(&a["tick"]).total_cmp(&num(&b["tick"]))); v }
fn labels(s: &Session) -> Vec<String> { let mut v = s.marks_of("dyn"); v.sort_by(|a, b| num(&a["tick"]).total_cmp(&num(&b["tick"]))); v.iter().map(|m| str_of(&m["label"])).collect() }
fn wedge(m: &Value) -> bool { !m["anchors"].is_null() }
fn kept(s: &Session, t: usize) -> String { s.track_data(t, "pins_text") }
/// the hairpin's right-click menu, its third item chosen
fn rclick(s: &Session, m: &Value) -> String { s.menu(s.mark_center(m), 3); s.win(|w| w.last_menu.clone()) }
/// the flute's notes first..last (from 1) selected, in the MIDI
fn select(s: &Session, first: usize, last: usize) {
    let v: Vec<N> = s.notes_of(0).into_iter().enumerate().map(|(i, x)| N { sel: (first..=last).contains(&(i + 1)), ..x }).collect();
    s.set_notes(0, 0, &v);
    s.idle(3);
}
/// ...and the note menu's item chosen
fn note_menu(s: &Session, first: usize, last: usize, label: &str) {
    select(s, first, last);
    let t = (first as i64 - 1) * Q;
    let h = s.find(json!({ "t1": t, "t2": t + 1 })).into_iter().next().expect("the note");
    s.menu(s.hit_center(&h), label);
    s.idle(3);
}
fn lane11(s: &Session) -> Vec<(i64, i32, i32)> { let mut v: Vec<_> = s.ccs_of(0, 11).iter().map(|c| (c.t, c.v, c.shape)).collect(); v.sort(); v }
fn vels(s: &Session, first: usize, last: usize) -> Vec<i32> { let mut v = s.notes_of(0); v.sort_by_key(|n| n.s); v[first - 1..last].iter().map(|n| n.vel).collect() }

#[test]
fn kept_as_text() {
    let _one = alone();
    let s = session(&ramp(), Some(qn(BAR)));
    let (texts, pp, dyns) = (drawn_texts(&s), pins(&s), s.marks_of("dyn"));
    let p = dyns.iter().find(|d| d["label"] == "p").expect("the p");
    assert!(texts.contains(&"cresc.".into()) && pp.len() == 1, "a crescendo kept as text is drawn as cresc.: {texts:?}");
    let m = &pp[0];
    assert!(!wedge(m) && near(num(&m["y2"]) - num(&m["y1"]), 1.9) && near(num(&m["x2"]) - num(&m["x1"]), 6.0 * 0.8 + 0.2) && m["label"] == "crescendo",
            "...its marking the word's box, no wedge ends to drag: {m}");
    assert!(num(&m["x1"]) >= num(&p["x2"]) && near(num(&m["y2"]) - 0.4, num(&p["y2"]) - 0.95), "...after the p at its start, on its baseline: {m} {p}");
    drop(s);

    let s = session(&[C { shape: 1, ..cc(BAR, 11, 80) }, cc(BAR + 2 * Q - 1, 11, 49)], Some(qn(BAR)));
    let (texts, pp) = (drawn_texts(&s), pins(&s));
    assert!(texts.contains(&"decresc.".into()) && pp.len() == 1 && !wedge(&pp[0]) && pp[0]["label"] == "diminuendo", "a diminuendo kept as text is drawn as decresc.");
}

#[test]
fn switched_from_its_menu() {
    let _one = alone();
    let s = session(&ramp(), None);
    let (texts, p) = (drawn_texts(&s), pins(&s));
    assert!(!texts.contains(&"cresc.".into()) && p.len() == 1 && wedge(&p[0]), "otherwise a wedge, no word");
    let steps = s.undo().len();
    let menu = rclick(&s, &p[0]);
    let (texts, p) = (drawn_texts(&s), pins(&s));
    assert!(menu.ends_with("|Write as text (cresc.)") && kept(&s, 0) == qn(BAR) && texts.contains(&"cresc.".into()) && !wedge(&p[0]),
            "right-click a wedge: Write as text (cresc.) writes it as text: {menu}");
    assert_eq!(s.undo()[steps..], ["hairpin as text"], "...one undo step");
    let menu = rclick(&s, &p[0]);
    let (texts, p) = (drawn_texts(&s), pins(&s));
    assert!(menu.ends_with("|Write as a hairpin") && kept(&s, 0).is_empty() && !texts.contains(&"cresc.".into()) && wedge(&p[0]), "right-click the word: Write as a hairpin puts the wedge back: {menu}");
}

#[test]
fn from_the_note_menu() {
    let _one = alone();
    let s = session(&[], None);
    note_menu(&s, 17, 19, "cresc. (text)");
    let (texts, p) = (drawn_texts(&s), pins(&s));
    assert!(kept(&s, 0) == qn(BAR - 1) && texts.contains(&"cresc.".into()) && p.len() == 1 && !wedge(&p[0]) && num(&p[0]["tick"]) == (BAR - 1) as f64,
            "note menu, cresc. (text): a crescendo written as text (from just before its first note): {}", kept(&s, 0));
    let l = lane11(&s);
    assert!(l.len() == 2 && l[0].2 == 1 && l[1].1 > l[0].1, "...its playback the crescendo's (a linear ramp): {l:?}");
    note_menu(&s, 17, 19, "Crescendo");
    let (texts, p) = (drawn_texts(&s), pins(&s));
    assert!(kept(&s, 0).is_empty() && !texts.contains(&"cresc.".into()) && wedge(&p[0]), "...Crescendo over the same notes: a wedge again");
    note_menu(&s, 21, 23, "decresc. (text)");
    assert!(drawn_texts(&s).contains(&"decresc.".into()), "note menu, decresc. (text): a diminuendo written as text");
    let words: Vec<Value> = pins(&s).into_iter().filter(|m| !wedge(m)).collect();
    s.click(s.mark_center(&words[0]));
    s.keys(&[DELETE]);
    assert!(!drawn_texts(&s).contains(&"decresc.".into()) && kept(&s, 0).is_empty(), "Delete on it: gone, no longer kept as text");
    drop(s);

    let s = session(&[], None);
    note_menu(&s, 17, 19, "cresc. (text)");
    s.keys(&[COPY]);
    select(&s, 25, 25);
    s.keys(&[PASTE]);
    s.idle(3);
    assert_eq!((kept(&s, 0), drawn_texts(&s).iter().filter(|t| *t == "cresc.").count()), (format!("{} {}", qn(BAR - 1), qn(BAR + 8 * Q - 1)), 2),
               "copied and pasted, a hairpin written as text is pasted as text");
}

#[test]
fn a_keyboard_s_hands() {
    let _one = alone();
    let rh: Vec<N> = (0..8).flat_map(|b| (0..4).map(move |q| n(b * 4 * Q + q * Q, b * 4 * Q + (q + 1) * Q, 72 + (q % 3) as i32))).collect();
    let lh: Vec<N> = (0..8).map(|b| n(b * 4 * Q, (b + 1) * 4 * Q, 48)).collect();
    let ramp = [C { shape: 1, ..cc(BAR / 2, 11, 49) }, cc(BAR / 2 + 2 * Q - 1, 11, 80)];
    let s = edit(project(vec![track("Harp", vec![]), track("R.H.", vec![item(0.0, 16.0, &rh).ccs(&ramp)]).within(0),
                              track("L.H.", vec![item(0.0, 16.0, &lh).ccs(&ramp)]).within(0).data("pins_text", &qn(BAR / 2))])
        .setting("space", "5").setting("page", "1").size(1400.0, 1000.0));
    s.idle(4);
    let (texts, p) = (drawn_texts(&s), pins(&s));
    assert!(texts.iter().filter(|t| *t == "cresc.").count() == 1 && p.len() == 1 && !wedge(&p[0]) && p[0]["staff"] == 1,
            "a keyboard's hairpin kept as text on one hand: drawn as text once, on the R.H. staff: {texts:?} {p:?}");
    rclick(&s, &p[0]);
    assert!(kept(&s, 2).is_empty() && kept(&s, 1).is_empty() && wedge(&pins(&s)[0]), "...Write as a hairpin clears it on every hand");
}

// ---- playback: on to the next dynamic, one linear ramp, the notes' velocities along it ----

fn text_case(ccs: &[C], label: &str, before: Option<&dyn Fn(&Session)>) -> Session {
    let s = session_on(ccs, None, false);
    if let Some(f) = before { f(&s) }
    note_menu(&s, 17, 19, label);
    s
}

#[test]
fn its_playback() {
    let _one = alone();
    let s = text_case(&[cc(P1, 11, 49), cc(BAR + 4 * Q - 1, 11, 65), cc(P25, 11, 96)], "cresc. (text)", None);
    assert_eq!(lane11(&s), [(P1, 49, 1), (P25, 96, 0)], "cresc. from a p, an f on note 25: one linear ramp from the p to the f (the point between gone)");
    let p = pins(&s);
    assert!(drawn_texts(&s) == ["cresc."] && p.len() == 1 && num(&p[0]["tick"]) == P1 as f64 && num(&p[0]["t2"]) == P25 as f64 && labels(&s) == ["p", "f"],
            "...drawn as cresc. from the p to the f, both markings kept: {p:?} {:?}", labels(&s));
    let v = vels(&s, 17, 25);
    let steps: Vec<i32> = v.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(v[0] == 49 && *v.last().unwrap() == 96 && steps.iter().all(|d| *d > 0) && steps[..steps.len() - 1].iter().max().unwrap() - steps[..steps.len() - 1].iter().min().unwrap() <= 1,
            "...its notes' velocities spread evenly from p to f: {v:?}");
    drop(s);

    let s = text_case(&[cc(P1, 11, 49), cc(P25, 11, 33)], "cresc. (text)", None);
    assert_eq!(lane11(&s), [(P1, 49, 1), (P24, 65, 0), (P25, 33, 0)], "cresc. from a p, a pp on note 25 (a slip): one level up by note 24, then the pp");
    assert!(drawn_texts(&s) == ["cresc."] && labels(&s) == ["p", "pp"], "...drawn as cresc., the pp kept");
    drop(s);

    let p_on_25 = |s: &Session| { select(s, 25, 25); s.key_menu(CTRL_E, "p") };
    let s = text_case(&[cc(P1, 11, 49)], "cresc. (text)", Some(&p_on_25));
    assert!(lane11(&s) == [(P1, 49, 1), (P24, 65, 0), (P25, 49, 0)] && labels(&s) == ["p", "p"], "cresc. from a p, a p again on note 25 (equal: a slip): {:?}", lane11(&s));
    drop(s);

    let s = text_case(&[cc(P1, 11, 96), cc(P25, 11, 49)], "decresc. (text)", None);
    let v = vels(&s, 17, 25);
    assert!(lane11(&s) == [(P1, 96, 1), (P25, 49, 0)] && drawn_texts(&s) == ["decresc."] && v[0] == 96 && *v.last().unwrap() == 49 && v.windows(2).all(|w| w[1] < w[0]),
            "decresc. from an f, a p on note 25: one linear ramp down, the velocities with it: {:?} {v:?}", lane11(&s));
    drop(s);
    let s = text_case(&[cc(P1, 11, 96), cc(P25, 11, 112)], "decresc. (text)", None);
    assert_eq!(lane11(&s), [(P1, 96, 1), (P24, 81, 0), (P25, 112, 0)], "decresc. from an f, an ff on note 25 (a slip): one level down by note 24, then the ff");
    drop(s);
    let s = text_case(&[cc(P1, 11, 49)], "cresc. (text)", None);
    assert!(lane11(&s) == [(P1, 49, 1), (BAR + 2 * Q - 1, 65, 0)] && drawn_texts(&s) == ["cresc."], "cresc. with no marking after it: over the selection, one level up");
    drop(s);

    let fp_on_25 = |s: &Session| { select(s, 25, 25); s.key_menu(CTRL_E, "fp") };
    let s = text_case(&[cc(P1, 11, 49)], "cresc. (text)", Some(&fp_on_25));
    let l = lane11(&s);
    assert!(l[..3] == [(P1, 49, 1), (P25 - 1, 97, 0), (P25, 127, 0)] && labels(&s) == ["p", "fp"] && drawn_texts(&s) == ["cresc."],
            "cresc. from a p to an fp: up to f just before it, the fp kept: {l:?} {:?}", labels(&s));
}

#[test]
fn a_wedge_written_as_text_runs_on() {
    let _one = alone();
    let s = session(&[cc(P1, 11, 49), cc(P25, 11, 96)], None);
    note_menu(&s, 17, 19, "Crescendo");
    let before = lane11(&s);
    rclick(&s, &pins(&s)[0]);
    assert!(before == [(P1, 49, 1), (BAR + 2 * Q - 1, 65, 0), (P25, 96, 0)] && lane11(&s) == [(P1, 49, 1), (P25, 96, 0)] && drawn_texts(&s) == ["cresc."],
            "a wedge over notes 17-19, Write as text: its ramp runs on to the f on note 25: {before:?} {:?}", lane11(&s));
    assert_eq!(s.last_undo(), "hairpin as text", "...one undo step");
    rclick(&s, &pins(&s)[0]);
    let p = pins(&s);
    assert!(lane11(&s) == [(P1, 49, 1), (P25, 96, 0)] && wedge(&p[0]) && num(&p[0]["t2"]) == P25 as f64, "...Write as a hairpin: the wedge, drawn to the f, the ramp kept: {p:?}");
}
