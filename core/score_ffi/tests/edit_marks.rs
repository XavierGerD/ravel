//! Markings written from the palette and the menus, dragged, flipped and deleted.
use crate::common;
use common::draw::{glyph, Kind};
use common::edit::*;
use common::*;

/// a flute with an f, a staccato on note 2, a pizz. on note 4
fn marked(second: C) -> Project { scale_cc(&[cc(0, 11, 96), cc(959, 15, 3), second, cc(2879, 18, 12)]) }
fn staccato_ends() -> Project { marked(cc(1919, 15, 0)) }
/// where a dynamic is drawn
fn dyn_at(s: &Session, d: &str) -> Vec<P> { s.score_ops().iter().filter(|o| o.face == "Leland Text" && o.s == dynamic(d)).map(|o| (o.x + 4.0, o.base() - 3.0)).collect() }
fn dots(s: &Session) -> Vec<P> { s.glyphs_of(glyph::DOT).iter().map(|o| { let m = score_core::glyphs::glyph("augDot"); (o.x + (m.x0 + m.x1) / 2.0 * o.size / 4.0, o.base() - (m.y0 + m.y1) / 2.0 * o.size / 4.0) }).collect() }
/// a note marking on to the end of the scale's clip: with the notation lanes, its MIDI off where the clip's notes
/// end, as the score has it (the next clip's notes aren't staccato)
fn ended(mut lane: Vec<(i64, i32)>) -> Vec<(i64, i32)> { if lanes() { lane.push((7680, 0)) } lane }
fn words(s: &Session, w: &str) -> usize { s.score_ops().iter().filter(|o| o.is(Kind::Text) && o.s == w).count() }

both! {
fn dynamics_from_the_palette() {
    let s = edit(scale());
    s.palette(3, 3, 2);
    assert_eq!(s.lane(0, 11), [], "nothing selected: nothing");
    s.pick(2);
    s.palette(3, 3, 2);
    assert_eq!((s.lane(0, 11).iter().map(|c| c.1).collect::<Vec<_>>(), s.undo()), (vec![96], vec!["dynamic f".to_string()]));
    drop(s);
    let s = edit(scale());
    for i in [0, 2] { s.pick(i); s.palette(3, 3, 2) }
    assert_eq!((s.lane(0, 11), s.clip_data(0, 0, "mark_repeats").as_str(), dyn_at(&s, "f").len()), (vec![(0, 96), (1919, 96)], "11:1919.000", 2), "f again: a reminder, drawn");
    drop(s);
    let s = edit(scale());
    s.pick(2);
    s.palette(3, 5, 1);
    let l: Vec<_> = s.ccs_of(0, 11).iter().map(|c| (c.t, c.v, c.shape)).collect();
    assert_eq!(l.iter().map(|c| (c.1, c.2)).collect::<Vec<_>>(), [(127, 0), (127, 1), (49, 0)], "fp: full, held a moment, down to p");
    assert!(l[1].0 > l[0].0 && l[2].0 - l[0].0 == 481, "{l:?}");
    assert_eq!((s.last_undo().as_str(), dyn_at(&s, "fp").len()), ("dynamic fp", 1));
    drop(s);
    let s = edit(scale());
    s.pick_to(3, 6);
    s.palette(3, 6, 2);
    assert_eq!(s.last_undo(), "diminuendo");
}

fn an_sfz() {
    let s = edit(scale());
    s.pick(0);
    s.palette(3, 5, 2);
    assert_eq!((s.lane(0, 25).iter().map(|c| c.1).collect::<Vec<_>>(), s.lane(0, 11), s.undo()), (vec![8, 0], vec![], vec!["sfz".to_string()]), "played as an accent");
    assert_eq!((words(&s, "sfz"), s.glyphs_of(&char_of("accent")).len()), (1, 0), "written as a word");
}

fn a_technique_repeated() {
    let s = edit(scale());
    for i in [0, 1] { s.note_menu(i, "Technique>pizz.") }
    assert_eq!((s.lane(0, 18), s.clip_data(0, 0, "mark_repeats").as_str(), words(&s, "pizz.")), (vec![(0, 12), (959, 12)], "18:959.000", 2));
    s.keys(&[ESC]);
    s.click(s.between(0, 1));
    s.keys(&[COPY]);
    s.click(s.between(4, 5));
    s.keys(&[PASTE]);
    assert_eq!((s.clip_data(0, 0, "mark_repeats").as_str(), s.lane(0, 18).len()), ("18:959.000 18:4799.000", 4), "copied with its bar");
}

fn double_accidentals() {
    let s = edit(scale());
    s.pick(0);
    s.palette(2, 2, 1);
    assert_eq!((s.pitches(0)[0], s.clip_data(0, 0, "spell").as_str(), s.glyphs_of(glyph::DOUBLE_SHARP).len()), (74, "0:74:0", 1), "a C double sharp");
    s.palette(2, 3, 2);
    assert_eq!((s.clip_data(0, 0, "spell").as_str(), s.glyphs_of(glyph::DOUBLE_FLAT).len()), ("0:74:2", 1), "respelled: an E double flat");
}

// ---- dragged ----

fn moved_up_and_down() {
    let s = edit(staccato_ends());
    let sp = s.space();
    let f = dyn_at(&s, "f")[0];
    s.click(f);
    s.drag(f, (f.0, f.1 - 2.0 * sp));
    let now = dyn_at(&s, "f");
    assert!(now.len() == 1 && (now[0].1 - f.1 + 2.0 * sp).abs() < 1.5, "two spaces up: {f:?} {now:?}");
    assert_eq!((s.track_data(0, "marks_dy").as_str(), s.last_undo().as_str()), ("dyn:0:f=-2;", "move marking"));
    let d = dots(&s)[0];
    s.click(d);
    s.drag(d, (d.0, d.1 + 1.5 * sp));
    let now = dots(&s);
    assert!(now.len() == 1 && (now[0].1 - d.1 - 1.5 * sp).abs() < 1.5, "one and a half down: {d:?} {now:?}");
    assert_eq!(s.track_data(0, "marks_dy"), "artic:960:staccato=1.5;dyn:0:f=-2;");
    assert_eq!(s.lane(0, 11), [(0, 96)]);
}

fn moved_to_other_notes() {
    let s = edit(staccato_ends());
    let (h, f) = (s.heads(), dyn_at(&s, "f")[0]);
    s.click(f);
    assert!(s.ops().iter().any(|o| o.is(Kind::Line) && near(o.c[3], 0.55)), "an arrow to its note");
    let mid = s.drag_with(f, (h[2].0, f.1), LMB, |s| dyn_at(s, "f"));
    assert!(mid.len() == 1 && (mid[0].0 - f.0 - (h[2].0 - h[0].0)).abs() < 6.0, "shown under note 3 as it goes: {mid:?}");
    assert_eq!(s.lane(0, 11), [(1919, 96)]);
    let d = dots(&s)[0];
    s.click(d);
    let mid = s.drag_with(d, (h[3].0, d.1), LMB, dots);
    assert!(mid.len() == 1 && (mid[0].0 - h[3].0).abs() < 8.0, "on note 4: {mid:?}");
    assert_eq!(s.lane(0, 15).into_iter().filter(|c| c.1 != 0).collect::<Vec<_>>(), [(2879, 3)]);
}

fn beams_and_flags_dragged() {
    let s = edit(flute(8.0, &[n(0, 480, 72), n(480, 960, 76), n(960, 1440, 79), n(1440, 1920, 74), n(1920, 2400, 77)]));
    let sp = s.space();
    // (its two ends' heights, where they and its middle are drawn)
    let of = |kind: &str| {
        let m = s.marks_of(kind)[0].clone();
        let a: Vec<f64> = list(&m["anchors"]).iter().map(num).collect();
        let hb: Vec<f64> = list(&m["hit"]).iter().map(num).collect();
        let mid = if hb.is_empty() { s.mark_center(&m) } else { s.placed().mark_screen(&m, (hb[0] + hb[2]) / 2.0, (hb[1] + hb[3]) / 2.0) };
        let ends: Vec<(f64, P)> = a.chunks(2).map(|p| (p[1], s.placed().mark_screen(&m, p[0], p[1]))).collect();
        (num(&m["tick"]) as i64, ends, mid)
    };
    let kept = || s.track_data(0, "marks_dy");
    let (t, b0, mid) = of("beam");
    s.click(mid);
    assert_eq!(s.picked(), "beam");
    s.drag(mid, (mid.0, mid.1 - 2.0 * sp));
    let b1 = of("beam").1;
    assert_eq!(kept(), format!("beam:{t}:1.1=-2;beam:{t}:1.2=-2;"), "moved whole");
    assert!((0..2).all(|i| near(b1[i].0, b0[i].0 - 2.0)));
    s.click(b1[1].1);
    s.drag(b1[1].1, (b1[1].1 .0, b1[1].1 .1 + sp));
    let b2 = of("beam").1;
    assert_eq!((kept(), s.last_undo().as_str()), (format!("beam:{t}:1.1=-2;beam:{t}:1.2=-1;"), "move beam"), "its last end alone");
    assert!(near(b2[0].0, b1[0].0) && near(b2[1].0, b1[1].0 + 1.0));
    s.keys(&[DELETE]);
    let b3 = of("beam").1;
    assert!(kept().is_empty() && (0..2).all(|i| near(b3[i].0, b0[i].0)), "deleted: back");
    let (t, f0, mid) = of("flag");
    s.click(mid);
    assert_eq!(s.picked(), "flag");
    let tip = f0[0].1;
    s.drag(tip, (tip.0, tip.1 - 1.5 * sp));
    assert_eq!((kept(), s.last_undo().as_str()), (format!("stem:{t}:1=-1.5;"), "move stem"), "a flag's: its stem longer");
    assert!(near(of("flag").1[0].0, f0[0].0 - 1.5));
}

fn an_articulation_flipped() {
    let s = edit(flute(8.0, &quarters(0, &[64, 65, 67, 69, 64, 65, 67, 69])));
    s.note_menu(0, "Articulation>Staccato");
    // (the dot's middle, its head's, its stem's end, which way)
    let at = || { let m = s.marks_of("artic").into_iter().find(|m| m["tick"] == 0).unwrap(); let h = s.hit(0, 64); ((num(&m["y1"]) + num(&m["y2"])) / 2.0, (num(&h["y1"]) + num(&h["y2"])) / 2.0, num(&h["ev"]["tip"]), str_of(&h["ev"]["stem"])) };
    let flip = || { s.click(s.mark_center(&s.marks_of("artic")[0])); assert_eq!(s.picked(), "artic"); s.typed("x"); at() };
    let w = at();
    assert!(w.3 == "up" && w.0 > w.1, "under the head: {w:?}");
    let w = flip();
    assert!(s.clip_data(0, 0, "notation") == "0:a" && w.0 < w.2, "over its stem's end: {w:?}");
    s.pick(0);
    s.typed("x");
    let w = at();
    assert!(w.3 == "down" && w.0 > w.2, "the stem flipped: under its end: {w:?}");
    let w = flip();
    assert!(w.3 == "down" && w.0 < w.1, "again: over the head: {w:?}");
}

// ---- selected, deleted ----

fn boxed() {
    let s = edit(staccato_ends());
    let f = dyn_at(&s, "f")[0];
    s.drag((f.0 - 16.0, f.1 - 19.0), (f.0 + 26.0, f.1 + 15.0));
    assert!(s.score_ops().len() < s.ops().len() && s.ops().iter().any(|o| o.is(Kind::Frame) && o.x > 90.0 && o.y < f.1 && o.y + o.h > f.1), "the f in the box: selected");
    s.keys(&[DELETE]);
    assert_eq!((s.lane(0, 11).len(), s.notes().len()), (0, 8));
}

fn clicked_and_deleted() {
    let s = edit(staccato_ends());
    let d = dots(&s);
    assert_eq!(d.len(), 1);
    s.click(d[0]);
    s.keys(&[DELETE]);
    assert!(s.lane(0, 15).iter().all(|c| c.1 == 0) && s.notes().len() == 8);
    assert_eq!(s.last_undo(), "remove staccato");
    let z = s.texts().into_iter().find(|o| o.s == "pizz.").unwrap();
    s.click((z.x + 5.0, z.y + 10.0));
    s.keys(&[DELETE]);
    assert_eq!(s.lane(0, 18), []);
    let (f, sp) = (dyn_at(&s, "f")[0], s.space());
    s.click(f);
    let b: Vec<_> = s.ops().into_iter().filter(|o| o.is(Kind::Frame) && o.x <= f.0 && f.0 <= o.x + o.w && o.y < f.1 && f.1 < o.y + o.h).collect();
    let base = f.1 + 3.0;
    assert!(b.len() == 1 && b[0].y + b[0].h >= base + 0.8 * sp && b[0].y <= base - 1.9 * sp, "its box takes all of it in: {b:?}");
    s.keys(&[DELETE]);
    assert_eq!(s.lane(0, 11), []);
}

fn a_staccato_carried_on() {
    let s = edit(marked(cc(0, 1, 0)));
    let d = dots(&s);
    assert_eq!(d.len(), 7, "from note 2 on");
    s.click(d[1]);
    s.keys(&[DELETE]);
    assert_eq!((s.lane(0, 15), dots(&s).len()), (ended(vec![(959, 3), (1919, 0), (2879, 3)]), 6), "off one of them");
}

fn a_staccato_left_on() {
    // (on after an item's last notes, never off)
    let left = || edit({ let mut p = flute(8.0, &quarters(0, &[72, 74, 76, 77])); p.tracks[0].items[0].ccs = vec![cc(1919, 15, 3)]; p });
    let s = left();
    s.pick(3);
    s.typed_with("5", ALT);
    s.typed("ng");
    s.keys(&[ESC]);
    assert!(s.starts(0).contains(&3840));
    assert_eq!((s.lane(0, 15), dots(&s).len()), (vec![(1919, 3), (3839, 0)], 2), "a note after them: not staccato");
    drop(s);
    let s = left();
    s.note_menu(3, "Articulation>Clear articulations");
    assert_eq!(s.lane(0, 15), [(1919, 3), (2879, 0)], "cleared on the last: not put back after it");
    s.pick(3);
    s.typed("ng");
    s.keys(&[ESC]);
    assert_eq!((dots(&s).len(), s.notes().len()), (1, 5));
    drop(s);
    // nor is it the next item's
    let a: Vec<N> = (0..4).map(|i| n(i * Q, i * Q + Q / 2, 72 + i as i32)).collect();
    let s = edit(project(vec![track("Flute", vec![item(0.0, 4.0, &a).ccs(&[cc(0, 15, 3)]), item(4.0, 4.0, &quarters(0, &[76, 77, 78, 79]))])]));
    let mut t: Vec<i64> = s.marks_of("artic").iter().filter(|m| m["name"] == "staccato").map(|m| num(&m["tick"]) as i64).collect();
    t.sort();
    assert_eq!(t, [0, 960, 1920, 2880]);
}

fn an_articulation_on_some_notes() {
    // (a staccato carried from note 6 on)
    let s = edit(scale_cc(&[cc(4799, 15, 3)]));
    s.pick(1);
    s.click_with(s.heads()[3], LMB | CTRL);
    assert_eq!(s.selected(0), [960, 2880]);
    s.menu(s.heads()[3], "Articulation>Accent");
    s.keys(&[ESC]);
    s.pick(4);
    s.note_menu(4, "Articulation>Staccatissimo");
    assert_eq!(s.lane(0, 25), [(959, 8), (1919, 0), (2879, 8), (3839, 0)], "off before the note between");
    assert_eq!(s.lane(0, 15), ended(vec![(3839, 4), (4799, 3)]), "the staccato after it comes back");
}

fn let_ring() {
    let s = edit(flute(16.0, &quarters(0, &[72, 74, 76, 77, 72, 81, 83, 84])));
    let said = || s.score_ops().into_iter().filter(|o| o.is(Kind::Text) && ["let ring", "ord."].contains(&o.s.as_str())).map(|o| o.s).collect::<Vec<_>>();
    s.note_menu(0, "Technique>let ring");
    assert_eq!(s.played(0)[..5], [(0, 3840, 72), (960, 8640, 74), (1920, 9600, 76), (2880, 10560, 77), (3840, 11520, 72)], "two bars, or to its pitch's next");
    assert_eq!((s.heads().len(), said(), s.last_undo().as_str()), (8, vec!["let ring".to_string()], "let ring"));
    s.note_menu(2, "Technique>let ring off");
    assert_eq!(s.played(0)[..5], [(0, 3840, 72), (960, 8640, 74), (1920, 2880, 76), (2880, 3840, 77), (3840, 4800, 72)], "off from there");
    assert_eq!(said(), ["let ring", "ord."]);
}

fn a_hairpin_s_goal() {
    // (pp, then a crescendo with an ff after it, or none)
    let run = |pins: (usize, usize), ff: u8, gone: bool| {
        let s = edit(scale());
        let dy = |i: usize, d: &str| { s.keys(&[ESC]); s.pick(i); s.key_menu(CTRL_E, d) };
        dy(0, "pp");
        if ff == 1 { dy(4, "ff") }
        s.keys(&[ESC]);
        s.pick_to(pins.0, pins.1);
        s.typed("h");
        if ff == 2 { dy(4, "ff") }
        if gone { let m = s.marks_of("dyn").into_iter().find(|m| m["tick"] == 3839).unwrap(); s.click(s.mark_center(&m)); s.keys(&[DELETE]) }
        let pins: Vec<(i64, i64)> = s.marks_of("pin").iter().map(|m| (num(&m["tick"]) as i64, num(&m["t2"]) as i64)).collect();
        (s.ccs_of(0, 11).iter().map(|c| (c.t, c.v, c.shape)).collect::<Vec<_>>(), pins)
    };
    let (a, b) = (run((0, 3), 1, false), run((0, 3), 2, false));
    assert_eq!(a.0, [(0, 33, 1), (3839, 112, 0)], "one ramp from pp to ff");
    assert_eq!(a, b, "written before or after");
    assert!(a.1.len() == 1 && a.1[0].0 == 0 && a.1[0].1 >= 3800, "drawn to it: {:?}", a.1);
    assert_eq!(run((0, 3), 0, false).0, [(0, 33, 1), (2879, 50, 0)], "none: a level up by its last note");
    assert_eq!(run((0, 3), 2, true).0, [(0, 33, 1), (2879, 50, 0)], "the ff taken away: that again");
    assert_eq!(run((0, 1), 2, false).0, [(0, 33, 1), (959, 50, 0), (3839, 112, 0)], "one further on: the hairpin as it was");
}

fn a_staccato_over_crossed_notes() {
    let s = edit(project(vec![track("Piano", vec![]), track("R.H.", vec![item(0.0, 8.0, &[n(0, 480, 72), n(480, 720, 62)]).data("cross", "480:1")]).within(0),
        track("L.H.", vec![item(0.0, 8.0, &[n(Q, 4 * Q, 48)])]).within(0)]));
    let h = s.find(json!({})).into_iter().find(|h| h["ev"]["tick"] == 480 && h["note"]["pitch"] == 62).unwrap();
    let mut x = s.heads();
    x.sort_by(|a, b| a.0.total_cmp(&b.0));
    s.menu(x[1], "Articulation>Staccato");
    let m = s.marks_of("artic")[0].clone();
    let mid = |v: &Value| (num(&v["y1"]) + num(&v["y2"])) / 2.0;
    let top = num(&s.layout()["staves"][1]["top"]);
    assert!(mid(&h) < top - 1.0 && mid(&m) < mid(&h) - 0.5, "over the notes, not among their ledger lines: {} {} {top}", mid(&m), mid(&h));
}

fn ledger_lines_of_a_second() {
    // (C4 D4, then A3 B3)
    let s = edit(flute(8.0, &[n(0, 4 * Q, 60), n(0, 4 * Q, 62), n(4 * Q, 8 * Q, 57), n(4 * Q, 8 * Q, 59)]));
    let low = s.staff_tops()[0] + 4.0 * s.space();
    let mut l: Vec<(f64, f64, f64)> = s.score_ops().iter().filter(|o| o.is(Kind::Rect) && o.h <= 2.0 && o.w > 5.0 && o.w < 60.0 && o.y > low + 3.0 && o.y < low + 60.0).map(|o| (o.x, o.y, o.w)).collect();
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(l.len(), 3, "{l:?}");
    l[1..].sort_by(|a, b| a.1.total_cmp(&b.1));
    assert!((l[0].2 - l[2].2).abs() < 0.5 && l[1].2 > l[0].2 + 8.0, "the C's under it alone; under the A and B both, the A's under the A: {l:?}");
}
}

/// a part whose last notes are staccato, imported: at rest again after them, as an edit leaves it (with the notation
/// lanes off, the MIDI as the import writes it), so the take after this one doesn't start staccato
#[test]
fn imported_staccatos_end() {
    let _one = alone();
    let note = |step: &str, artic: &str| format!("<note><pitch><step>{step}</step><octave>5</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type>{artic}</note>");
    let stacc = "<notations><articulations><staccato/></articulations></notations>";
    let xml = format!(r#"<?xml version="1.0" encoding="UTF-8"?><score-partwise version="3.1"><part-list><score-part id="P1"><part-name>Flute</part-name></score-part></part-list><part id="P1"><measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>{}{}{}{}</measure></part></score-partwise>"#,
        note("C", ""), note("D", ""), note("E", stacc), note("F", stacc));
    let dir = folder("staccato-xml");
    let f = dir.join("flute.musicxml");
    std::fs::write(&f, xml).unwrap();
    let s = Session::new(project(vec![]).setting("notation_lanes", "0"));
    s.idle(1);
    s.act("import_from", json!({ "path": f.to_str().unwrap() }));
    s.idle(3);
    assert_eq!(s.starts(0), [0, 960, 1920, 2880]);
    assert_eq!(s.lane(0, 15), [(1919, 3), (3839, 0)], "on before the 3rd, off where the 4th stops");
}

/// a profile with one controller for its articulations (ord. 0, staccato 1, pizz. 3, arco 4): a staccato in a take
/// after one left in pizz. goes back to pizz., and to ord. once the pizz. is gone from the take before
#[test]
fn a_technique_carried_to_the_next_take() {
    let _one = alone();
    let res = folder("switch-profile");
    let dir = res.join("ScoreEditor/MIDI Profiles");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Switch.json"), json!({ "format": "ScoreEditor MIDI profile", "name": "Switch", "version": 1, "rules": {
        "ord": { "type": "cc", "cc": 32, "value": 0 }, "staccato": { "type": "cc", "cc": 32, "value": 1 },
        "pizzicato": { "type": "cc", "cc": 32, "value": 3 }, "arco": { "type": "cc", "cc": 32, "value": 4 } } }).to_string()).unwrap();
    let p = project(vec![track("Violin", vec![item(0.0, 4.0, &quarters(0, &[67, 69, 71, 72])).ccs(&[cc(0, 18, 12)]), item(4.0, 4.0, &quarters(0, &[74, 76, 77, 79]))])
        .data("midi_profile", "Switch")]);
    let s = Session::with(p, |w, _| w.resources = res.to_str().unwrap().into());
    s.idle(3);
    let on = |s: &Session, i: usize| { let mut v: Vec<(i64, i32)> = s.h.ccs(s.clips(0)[i]).iter().filter(|c| c.chanmsg == 0xB0 && c.msg2 == 32).map(|c| (c.ppq as i64, c.msg3)).collect(); v.sort(); v };
    s.note_menu(5, "Articulation>Staccato");
    assert_eq!(on(&s, 1), [(959, 1), (1919, 3)], "the second take's staccato, then the pizz. the first leaves on");
    let z = s.texts().into_iter().find(|o| o.s == "pizz.").unwrap();
    s.click((z.x + 5.0, z.y + 10.0));
    s.keys(&[DELETE]);
    assert_eq!(s.lane(0, 18), []);
    assert_eq!(on(&s, 1), [(959, 1), (1919, 0)], "no pizz. before it now: ord.");
}
