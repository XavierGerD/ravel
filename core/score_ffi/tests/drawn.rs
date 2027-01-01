//! What a line of the score is drawn with, as the view is sent it (mm from the line's corner): its start, markings and
//! notes moved by hand, staves given room or hidden, curves over a line break, texts.
use crate::common;
use common::draw::{glyph, Sent};
use common::place::hidden;
use common::*;

/// a flute, 24 bars of quarters
fn long() -> Project { flute(48.0, &run_of(0, 96, |i| 60 + ((i + 1) * 5) % 12)) }
fn lines(p: Project) -> Vec<Sent> { let s = Session::new(p); s.idle(4); s.sent() }
/// a line's drawing without its id: two sessions' compared
fn plain(l: &[Sent]) -> Vec<(i64, f64, f64, String)> { l.iter().map(|l| (l.page, l.x, l.y, l.text.clone())).collect() }
fn drawing(l: &[Sent]) -> Vec<&str> { l.iter().map(|l| l.text.as_str()).collect() }
/// a line's glyphs of the music font: what, x, y
fn glyphs(l: &Sent, face: &str) -> Vec<(String, f64, f64)> {
    l.records().iter().filter(|r| r[0] == "E" && r[1] == face).map(|r| (common::draw::unhex(r[r.len() - 1]), r[5].parse().unwrap(), r[6].parse().unwrap())).collect()
}
fn of(l: &Sent, what: &str) -> Vec<(f64, f64)> { glyphs(l, "Leland").into_iter().filter(|g| g.0 == what).map(|g| (g.1, g.2)).collect() }
/// a staff space, mm (7 mm staves)
const SP: f64 = 1.764;
fn white(r: &[&str]) -> bool { r[1..4] == ["1.000", "1.000", "1.000"] }

#[test]
fn a_line_s_start_meets_its_bars() {
    let _one = alone();
    let part = |name: &str, base: i64| track(name, vec![item(0.0, 48.0, &run_of(0, 96, |i| base + [0, 2, 4, 5, 7, 9, 10, 12][i as usize % 8]))]);
    let mut seen = 0;
    for mm in ["3.5", "4.1", "5", "6.3"] {
        let l = lines(project(vec![part("Flute 1", 77), part("Oboe 1", 72), part("Clarinet 1", 65), part("Bassoon 1", 53)]).setting("staff_mm", mm));
        for l in l.iter().skip(1).take(4) {
            // (the paper over what's before the bars, then the start's staff lines on it)
            let (mut paper, mut ends, mut on) = (None, vec![], false);
            for r in l.records() {
                if r[0] == "C" { on = white(&r) }
                if r[0] != "R" { continue }
                let v: Vec<f64> = r[1..5].iter().map(|v| v.parse().unwrap()).collect();
                if on && v[0] == 0.0 && v[3] > 5.0 { paper = Some(v[0] + v[2]) }
                else if paper.is_some_and(|p| v[3] < 0.3 && v[0] > 0.0 && v[0] + v[2] < p + 3.0) { ends.push(v[0] + v[2]) }
            }
            let gap = paper.unwrap() - ends.iter().copied().fold(f64::MAX, f64::min);
            assert!(gap.abs() < 0.002, "staves of {mm} mm: {gap} mm apart");
            seen += 1;
        }
    }
    assert!(seen >= 8, "{seen}");
}

#[test]
fn nothing_of_the_line_before_in_a_line_s_start() {
    let _one = alone();
    // (high sixteenths, on ledger lines over the staff: each line's last ones end close to its end)
    let notes: Vec<N> = (0..384).map(|i| n(i * Q / 4, (i + 1) * Q / 4, [86, 89, 91, 93][i as usize % 4])).collect();
    let l = lines(flute(48.0, &notes));
    assert!(l.len() >= 3, "{} lines", l.len());
    for (k, l) in l.iter().enumerate().skip(1) {
        // (the score's drawing, then the paper over what's before its bars: none of the score in front of where it
        // ends, over or under the staves it covers; a ledger line or a flag of the line before's last notes showed
        // in the line's header)
        let (mut on, mut score, mut paper) = (false, vec![], None);
        for r in l.records() {
            if r[0] == "C" { on = white(&r); continue }
            let v: Vec<f64> = r.iter().filter_map(|v| v.parse().ok()).collect();
            if r[0] == "R" && on && v[0] == 0.0 && v[3] > 5.0 { paper = Some(v[2]); break }
            match r[0] {
                "R" => score.push((r.join(" "), v[0] + v[2])),
                "E" => score.push((r.join(" "), v[3])),
                _ => {}
            }
        }
        let paper = paper.unwrap_or_else(|| panic!("line {k}: no paper"));
        let before: Vec<&String> = score.iter().filter(|s| s.1 < paper - 0.01).map(|s| &s.0).collect();
        assert!(before.is_empty(), "line {k}: drawn before its bars start ({paper} mm): {before:?}");
    }
}

#[test]
fn edits_drawn_as_if_opened_afresh() {
    let _one = alone();
    let s = Session::new(long().data("credit_title", "Symphony No. 1"));
    s.idle(4);
    let clip = s.clips(0)[0];
    s.h.note_select(clip, 1, true);
    s.idle(4);
    let mut notes = s.notes_of(0);
    notes[29].p = 79;
    s.set_notes(0, 0, &notes);
    s.idle(4);
    s.h.project_set_bytes("ScoreEditor", "breaks", b"3:line");
    s.idle(4);
    s.h.note_select(clip, 1, false);
    s.idle(6);
    let mut fresh = notes.clone();
    fresh[1].sel = false;
    let f = Session::new(flute(48.0, &fresh).data("credit_title", "Symphony No. 1").data("breaks", "3:line"));
    f.idle(4);
    let (a, b) = (plain(&s.sent()), plain(&f.sent()));
    assert_eq!(a.len(), b.len());
    for (i, (a, b)) in a.iter().zip(&b).enumerate() { assert!(a == b, "line {i}: at {:?}, afresh {:?}", (a.0, a.1, a.2), (b.0, b.1, b.2)) }
    assert_eq!(s.win(|w| w.scene.lines().next().map(String::from)), f.win(|w| w.scene.lines().next().map(String::from)));
    // what the editor asks of it, too: what's at each point, the markings
    let probe = |s: &Session| {
        let (w, h) = (num(&s.layout()["width"]), num(&s.layout()["height"]));
        let mut out = vec![];
        for i in 0..200 { for k in 0..12 { let (x, y) = (w * i as f64 / 200.0, h * k as f64 / 12.0); out.push((score_ffi::ScoreCore_NoteAt(x, y), score_ffi::ScoreCore_MarkAt(x, y))) } }
        (out, s.marks(json!({})))
    };
    s.frame();
    let a = probe(&s);
    f.frame();
    let b = probe(&f);
    assert!(a.0.iter().filter(|a| a.0 > 0).count() > 20, "notes under some");
    assert!(a.0 == b.0 && a.1 == b.1);
}

#[test]
fn a_tempo_on_a_dotted_beat() {
    let _one = alone();
    let s = Session::new(long());
    s.idle(3);
    s.type_in("q.|60");
    s.menu(s.bar_point(2), "Tempo at bar 2...");
    s.idle(3);
    let l = &s.sent()[0];
    let metro = score_core::glyphs::metro_text("q.");
    let drawn: String = glyphs(l, "Leland").into_iter().map(|g| g.0).filter(|g| metro.contains(g.as_str())).collect();
    assert!(drawn.ends_with(&metro), "a dotted quarter, after bar 1's: {drawn:?}");
    assert!(l.texts("Edwin").contains(&"= 60".to_string()), "{:?}", l.texts("Edwin"));
    let m = s.h.tempo_marker(s.h.tempo_count().unwrap() - 1).unwrap();
    assert!(near(m.bpm, 90.0), "60 dotted quarters a minute: {m:?}");
}

#[test]
fn an_8va_line() {
    let _one = alone();
    let up = |p: Project| lines(p).remove(0);
    let flat = up(long());
    let mut p = long();
    p.tracks[0] = p.tracks[0].clone().data("ottava", "4:12:1;");
    let l = up(p);
    assert!(l.texts("").contains(&"8va".to_string()), "{:?}", l.texts(""));
    // (its first bar as it was; the notes of the next two 7 steps lower)
    let (a, b) = (of(&flat, glyph::BLACK), of(&l, glyph::BLACK));
    let down: Vec<f64> = a.iter().zip(&b).take(12).map(|(a, b)| (b.1 - b.1.min(f64::MAX) + b.1 - a.1) / (SP / 2.0)).collect();
    let off = down[0];
    for (i, d) in down.iter().enumerate() { assert!((d - off - if i < 4 { 0.0 } else { 7.0 }).abs() < 0.1, "note {i}: {d} steps, {down:?}") }
}

#[test]
fn lyrics() {
    let _one = alone();
    let mut p = long();
    p.tracks[0] = p.tracks[0].clone().data("lyrics", "0\t-\tHel\n1\t\tlo\n2\t_\tworld\n5\t\tend\n");
    let l = &lines(p)[0];
    let words: Vec<String> = l.texts("").into_iter().filter(|t| ["Hel", "lo", "world", "-", "end"].contains(&t.as_str())).collect();
    assert_eq!(words.iter().filter(|w| *w != "-").collect::<Vec<_>>(), ["Hel", "lo", "world", "end"]);
    let at = |w: &str| { let r = l.records().into_iter().find(|r| r[0] == "T" && common::draw::unhex(r[r.len() - 1]) == w).unwrap(); (r[5].parse::<f64>().unwrap(), r[6].parse::<f64>().unwrap()) };
    let (lines, heads) = (l.staff_lines(), of(l, glyph::BLACK));
    assert!(["Hel", "lo", "world", "end"].iter().all(|w| at(w).1 > lines[4]), "under the staff");
    for (w, i) in [("Hel", 0), ("lo", 1), ("world", 2), ("end", 5)] { assert!((at(w).0 - heads[i].0).abs() < 4.0 * SP, "{w} under its note: {:?}, {:?}", at(w), heads[i]) }
}

#[test]
fn let_ring() {
    let _one = alone();
    let mut p = long();
    p.tracks[0].items[0] = p.tracks[0].items[0].clone().ccs(&[cc(0, 103, 1), cc(7680, 103, 0)]);
    assert_eq!(lines(p)[0].texts("").into_iter().filter(|t| t == "let ring" || t == "ord.").collect::<Vec<_>>(), ["let ring", "ord."]);
}

// ---- moved by hand ----

fn lifted(offs: &str) -> Sent {
    let mut p = long();
    p.tracks[0].items[0] = p.tracks[0].items[0].clone().ccs(&[cc(0, 11, 96), cc(959, 15, 3)]);
    if !offs.is_empty() { p.tracks[0] = p.tracks[0].clone().data("marks_dy", offs) }
    lines(p).remove(0)
}
#[test]
fn a_dynamic_moved() {
    let _one = alone();
    let y = |l: &Sent| glyphs(l, "Leland_Text")[0].2 - l.staff_lines()[0];
    let up = y(&lifted("")) - y(&lifted("dyn:0:f=-3;"));
    assert!((up - 3.0 * SP).abs() < 0.1, "3 spaces up: {up} mm");
}

#[test]
fn a_beam_s_ends_and_a_stem_moved() {
    let _one = alone();
    let p = |offs: &str| {
        let mut notes = vec![];
        for b in 0..12i64 {
            let at = b * 4 * Q;
            notes.extend((0..4).map(|k| n(at + k * 480, at + (k + 1) * 480, 72 + k as i32 * 2)));
            notes.push(n(at + 1920, at + 2400, 77));
        }
        let mut p = flute(24.0, &notes);
        if !offs.is_empty() { p.tracks[0] = p.tracks[0].clone().data("marks_dy", offs) }
        let s = Session::new(p);
        s.idle(4);
        // (what the editor drags: each beam's, each flag's ends)
        let mut m = s.marks_of("beam");
        m.extend(s.marks_of("flag"));
        m.sort_by(|a, b| num(&a["tick"]).total_cmp(&num(&b["tick"])));
        let ys: Vec<(String, f64, Vec<f64>)> = m.iter().take(3).map(|m| (str_of(&m["kind"]), num(&m["tick"]), list(&m["anchors"]).iter().map(num).collect())).collect();
        (s.sent().remove(0), ys)
    };
    let ((l0, a0), (l1, a1)) = (p(""), p("beam:0:1.1=-2;beam:0:1.2=1;stem:1920:1=-1.5;"));
    assert_ne!(l0.text, l1.text);
    assert_eq!((a0.len(), a0.iter().map(|a| (a.0.as_str(), a.1)).collect::<Vec<_>>()), (3, vec![("beam", 0.0), ("beam", 960.0), ("flag", 1920.0)]));
    assert!(a0[0] != a1[0] && a0[1] == a1[1] && a0[2] != a1[2], "the ends dragged move, the beam between them not: {a0:?} {a1:?}");
}

#[test]
fn an_articulation_flipped() {
    let _one = alone();
    let dot = |look: &str| {
        let mut p = long();
        let mut i = p.tracks[0].items[0].clone().ccs(&[cc(0, 15, 3)]);
        if !look.is_empty() { i = i.data("notation", look) }
        p.tracks[0].items[0] = i;
        p.tracks[0] = p.tracks[0].clone().data("midi_profile", "Sample");
        let l = lines(p).remove(0);
        let head = of(&l, glyph::BLACK)[0];
        let dots: Vec<f64> = glyphs(&l, "Leland").into_iter().filter(|g| g.0 == glyph::DOT).filter(|g| (g.1 - head.0).abs() < 2.0 * SP).map(|g| g.2 - head.1).collect();
        assert_eq!(dots.len(), 1, "the first note's staccato: {dots:?}");
        dots[0]
    };
    let (usual, flipped) = (dot(""), dot("0:a"));
    assert!(usual * flipped < 0.0, "on its head's side, then its stem's: {usual} {flipped}");
}

#[test]
fn two_voices_articulations() {
    let _one = alone();
    // (a staccato in each voice, at once)
    let notes = [n(0, 2 * Q, 72), n(2 * Q, 4 * Q, 76), n(0, Q, 69).chan(1), n(Q, 2 * Q, 67).chan(1), n(2 * Q, 4 * Q, 65).chan(1)];
    let on = |t: i64, v: i32, chan: i32| C { chan, ..cc(t, 15, v) };
    let mut p = flute(8.0, &[]);
    p.tracks[0].items[0] = item(0.0, 8.0, &notes).ccs(&[on(0, 3, 0), on(959, 0, 0), on(0, 3, 1), on(959, 0, 1)]);
    p.tracks[0] = p.tracks[0].clone().data("midi_profile", "Sample");
    let l = lines(p).remove(0);
    let (top, all) = (of(&l, glyph::HALF)[0], glyphs(&l, "Leland"));
    let arts: Vec<_> = all.iter().filter(|g| g.0 == glyph::DOT).collect();
    let low = of(&l, glyph::BLACK)[0];
    assert_eq!(arts.len(), 2, "one each: {arts:?}");
    assert!(arts.iter().any(|a| a.2 < top.1) && arts.iter().any(|a| a.2 > low.1), "each on its voice's stem's side, {top:?} {low:?}: {arts:?}");
}

#[test]
fn six_eight_in_two_beats() {
    let _one = alone();
    let q = Q;
    let p = flute(6.0, &[n(0, q / 2, 72), n(3 * q / 2, 2 * q, 74), n(7 * q / 2, 9 * q / 2 + q / 4, 76)]).markers(&[mk(0.0, 120.0, 6, 8)]);
    let l = lines(p).remove(0);
    let mut seen: Vec<(f64, String)> = glyphs(&l, "Leland").into_iter().filter(|g| ["\u{e4e4}", "\u{e4e5}", "\u{e4e6}", "\u{e4e7}", glyph::BLACK, glyph::HALF].contains(&g.0.as_str())).map(|g| (g.1, g.0)).collect();
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    let word: String = seen.iter().map(|g| match g.1.as_str() { "\u{e4e4}" => "w", "\u{e4e5}" => "q", "\u{e4e6}" => "8", "\u{e4e7}" => "s", _ => "N" }).collect();
    // (each beat an 8th and two 8th rests; then an 8th rest, the note a dotted quarter, two more)
    assert!(word.starts_with("N88N88"), "rests by 8ths on both beats: {word}");
    assert_eq!(&word[6..], "8N88", "then a dotted one from the second 8th");
}

// ---- staves given room, or hidden, on a line ----

/// strings in a folder, the violin's staff hidden on bar 5's line
fn strings(gaps: &str) -> Project {
    let part = |base: i64, to: i64| vec![item(0.0, 24.0, &run_of(0, to, |i| base + (i * 2) % 7))];
    project(vec![track("Strings", vec![]), track("Violin", part(74, 8)).within(0), track("Viola", part(62, 48)).within(0), track("Cello", part(48, 48)).within(0)])
        .data("hide_staves", &format!("4:{}:0", guid(1))).data("line_gaps", gaps)
}
#[test]
fn room_on_one_line() {
    let _one = alone();
    let (plain, roomy) = (lines(strings("")), lines(strings(&format!("0:line=2;0:{}:0=3;0:{}:0=-2;", guid(2), guid(3)))));
    assert!(plain.len() >= 2 && plain.len() == roomy.len());
    let (a, b) = (drawing(&plain), drawing(&roomy));
    assert!(a[0] != b[0] && a[1..] == b[1..], "that line alone drawn otherwise");
    let (t, u) = (plain[0].staff_lines(), roomy[0].staff_lines());
    let gap = |l: &[f64], k: usize| l[5 * k] - l[5 * k - 1];
    assert!((gap(&u, 1) - gap(&t, 1) - 3.0 * SP).abs() < 0.05 && (gap(&u, 2) - gap(&t, 2) + 2.0 * SP).abs() < 0.05, "3 spaces more over the viola, 2 less over the cello");
    assert!(roomy[0].y > plain[0].y + 1.9 * SP && roomy[1].y > plain[1].y, "the line lower, the next ones too");
}

#[test]
fn a_piano_given_room_with_notes_across() {
    let _one = alone();
    let line = |gaps: String| {
        let (mut rh, mut lh) = (vec![], vec![]);
        for b in 0..24i64 {
            let at = b * 4 * Q;
            rh.extend((0i64..).zip([72, 50, 53, 76]).map(|(k, p)| n(at + k * 240, at + (k + 1) * 240, p)));
            rh.push(n(at + Q, at + 4 * Q, 55));
            lh.push(n(at + Q, at + 4 * Q, 48));
        }
        lines(project(vec![track("Piano", vec![]), track("R.H.", vec![item(0.0, 48.0, &rh).data("cross", "240:1 480:1")]).within(0), track("L.H.", vec![item(0.0, 48.0, &lh)]).within(0)])
            .data("line_gaps", &gaps)).remove(0)
    };
    let (flat, roomy, tight) = (line(String::new()), line(format!("0:{}:0=4;", guid(2))), line(format!("0:{}:0=-3;", guid(2))));
    // bar 1's group: its four heads, its beams' shapes, the stems
    let group = |l: &Sent| {
        let mut heads = of(l, glyph::BLACK);
        heads.sort_by(|a, b| a.0.total_cmp(&b.0));
        heads.truncate(4);
        let (x0, x1) = (heads[0].0, heads[3].0);
        let stems: Vec<Vec<f64>> = l.numbers("R").into_iter().filter(|r| (r[2] - 0.12 * SP).abs() < 0.01 && r[3] > 1.0 && r[0] > x0 - 1.0 && r[0] < x1 + 4.0).collect();
        let mut beams: Vec<(f64, f64)> = l.numbers("R").into_iter().filter(|r| r[2] > 8.0 && r[2] < 100.0 && (0.5..1.2).contains(&r[3]) && r[0] < x0 + 3.0 && r[0] > x0 - 1.0).map(|r| (r[1], r[3])).collect();
        for g in l.numbers("G") {
            let of = |k: usize| g.iter().skip(1 + k).step_by(2).copied().fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
            let (x, y) = (of(0), of(1));
            if x.0 > x0 - 1.0 && x.0 < x0 + 3.0 && x.1 > x1 && x.1 < x1 + 4.0 && y.1 - y.0 < 8.0 { beams.push((y.0, y.1 - y.0)) }
        }
        beams.sort_by(|a, b| a.0.total_cmp(&b.0));
        (heads, stems, beams)
    };
    let ((h0, _, b0), (h1, s1, b1)) = (group(&flat), group(&roomy));
    let top = |l: &Sent| l.staff_lines()[0];
    let moved: Vec<f64> = h0.iter().zip(&h1).map(|(a, b)| (b.1 - top(&roomy)) - (a.1 - top(&flat))).collect();
    for (k, want) in [0.0, 4.0 * SP, 4.0 * SP, 0.0].into_iter().enumerate() { assert!((moved[k] - want).abs() < 0.1, "the notes across moved with the lower staff, no other: {moved:?}") }
    assert!(!b0.is_empty() && b0.len() == b1.len(), "the beam whole: {b0:?} {b1:?}");
    // (how far down the room between the staves its middle is)
    let frac = |l: &Sent, b: &[(f64, f64)]| { let y = l.staff_lines(); let (a, z) = (b[0], b[b.len() - 1]); ((a.0 + z.0 + z.1) / 2.0 - y[4]) / (y[5] - y[4]) };
    assert!((frac(&flat, &b0) - frac(&roomy, &b1)).abs() < 0.02, "in its place between them: {} {}", frac(&flat, &b0), frac(&roomy, &b1));
    for k in [1, 2] { assert!(s1.iter().any(|s| s[1] > b1[0].0 && s[1] < b1[0].0 + b1[0].1 && (s[1] + s[3] - h1[k].1).abs() < 1.0), "its stem from the beam to the note: {:?} {b1:?} {s1:?}", h1[k]) }
    let clips = |l: &Sent| l.numbers("K").len();
    assert_eq!((clips(&roomy), clips(&tight)), (1, 1), "cut to the line's rect alone");
    let heads = |l: &Sent| of(l, glyph::BLACK).len() + of(l, glyph::HALF).len();
    assert_eq!(heads(&tight), heads(&flat), "less room: every note still there");
}

/// a flute and a string section, on one line
fn section(gaps: &str, ccs: &[C]) -> Session {
    let part = |name: &str, base: i64| track(name, vec![item(0.0, 24.0, &run_of(0, 48, |i| base + (i * 2) % 7))]);
    let mut viola = part("Viola", 62).within(1);
    viola.items[0] = viola.items[0].clone().ccs(ccs);
    let s = Session::new(project(vec![part("Flute", 76), track("Strings", vec![]), part("Violin I", 74).within(1), part("Violin II", 67).within(1), viola, part("Cello", 48).within(1)])
        .data("line_gaps", gaps).size(1100.0, 1300.0));
    s.h.set_edit_cursor(1.0, false, false);
    s.idle(4);
    s
}
fn gaps() -> String { format!("0:{}:0=6;0:{}:0=10;", guid(2), guid(5)) }
/// what's drawn over the first page, a record a line
fn over(s: &Session) -> Vec<String> { s.win(|w| w.overlay.split("\nP ").next().unwrap().split("\nW\n").next().unwrap().lines().map(String::from).collect()) }

#[test]
fn a_section_given_room() {
    let _one = alone();
    let (flat, roomy) = (section("", &[]), section(&gaps(), &[]));
    let cursor = |s: &Session| {
        let (mut on, mut out) = (false, vec![]);
        for l in over(s) {
            let f: Vec<&str> = l.split(' ').collect();
            if f[0] == "C" { on = f[1..5] == ["0.500", "0.500", "0.500", "0.800"] } else if f[0] == "R" && on { out.push(f[4].parse::<f64>().unwrap()) }
        }
        out
    };
    let (a, b) = (cursor(&flat), cursor(&roomy));
    assert!(a.len() == 1 && b.len() == 1 && b[0] > a[0] + 9.0 * SP, "the edit cursor one line across it all: {a:?} {b:?}");
    let (l0, l1) = (flat.sent().remove(0), roomy.sent().remove(0));
    let weights = |l: &Sent| { let mut w: Vec<String> = l.numbers("R").iter().filter(|r| r[2] > 100.0).map(|r| r[3].to_string()).collect(); w.sort(); w.dedup(); w };
    assert_eq!((weights(&l1).len(), weights(&l1)), (1, weights(&l0)), "every staff line of one weight");
    // the bracket's horns: small strips left of the staves, their shape kept
    let horns = |l: &Sent| {
        let mut out: Vec<Vec<f64>> = l.numbers("G").into_iter().map(|g| g[1..].to_vec()).filter(|g| {
            let y = g.iter().skip(1).step_by(2).copied().fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
            y.1 - y.0 < 5.0 && g.iter().step_by(2).copied().fold(f64::MAX, f64::min) < 25.0
        }).map(|g| g.iter().enumerate().map(|(i, v)| v - g[i % 2]).collect()).collect();
        out.sort_by(|a, b| a.partial_cmp(b).unwrap());
        out
    };
    let (h0, h1) = (horns(&l0), horns(&l1));
    assert!(h0.len() >= 2 && h0.len() == h1.len());
    // (to the output's rounding, whichever way they sorted)
    for a in &h0 { assert!(h1.iter().any(|b| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.03)), "a horn stretched: {a:?}") }
}

#[test]
fn a_dynamic_selected_on_a_line_given_room() {
    let _one = alone();
    let height = |gaps: &str| {
        let s = section(gaps, &[cc(0, 11, 96)]);
        let m = s.marks_of("dyn").remove(0);
        s.select_mark(&m);
        s.idle(3);
        let l = over(&s);
        let boxes: Vec<String> = l.windows(2).filter(|w| w[0].starts_with("C ") && w[0].split(' ').nth(4) == Some("0.180")).map(|w| w[1].split(' ').nth(4).unwrap().to_string()).collect();
        assert_eq!(boxes.len(), 1, "its box once: {l:?}");
        boxes[0].clone()
    };
    assert_eq!(height(""), height(&gaps()), "and whole");
}

fn winds(hide: usize, gaps: &str) -> Project {
    let part = |name: &str, base: i64| track(name, vec![item(0.0, 24.0, &run_of(0, 48, |i| base + i % 5))]);
    let mut tracks = vec![part("Flute", 72), part("Oboe", 69), part("Clarinet", 67)];
    tracks[hide].items = vec![item(0.0, 24.0, &[n(40 * Q, 41 * Q, 72)])];
    let p = project(tracks);
    let p = if gaps == "whole" { return p } else { p };
    p.data("hide_staves", &format!("0:{}:0", guid(hide))).data("line_gaps", gaps)
}
#[test]
fn room_under_a_hidden_staff() {
    let _one = alone();
    // (over the clarinet, the oboe above it hidden)
    let gap = |by: Option<i32>| {
        let l = lines(winds(1, &by.map_or(String::new(), |b| format!("0:{}:0={b};", guid(2)))));
        let y = l[0].staff_lines();
        assert_eq!(y.len(), 10, "the flute and the clarinet");
        y[5] - y[4]
    };
    let (plain, more, less) = (gap(None), gap(Some(2)), gap(Some(-3)));
    assert!((more - plain - 2.0 * SP).abs() < 0.05, "2 spaces more: {plain} {more}");
    assert!(less < plain - SP, "less: {plain} {less}");
}

#[test]
fn the_first_staff_hidden_on_the_first_line() {
    let _one = alone();
    for (p, staves) in [(winds(0, ""), 2), (winds(0, "whole"), 3)] {
        let l = lines(p).remove(0);
        let y = l.staff_lines();
        assert_eq!(y.len(), 5 * staves);
        let bar = l.numbers("R").into_iter().filter(|r| r[3] > 3.0 && r[2] < 1.0).min_by(|a, b| a[0].total_cmp(&b[0])).unwrap();
        assert!((bar[1] - y[0]).abs() < 0.3 && (bar[1] + bar[3] - y[y.len() - 1]).abs() < 0.3, "its system barline from the first staff shown to the last: {bar:?} {y:?}");
    }
    let s = Session::new(winds(0, ""));
    s.idle(2);
    assert_eq!(hidden(&s.pages()["systems"][0]), [1]);
}

#[test]
fn bar_numbers_moved() {
    let _one = alone();
    let at = |mode: &str, dy: &str| {
        let s = Session::new(flute(48.0, &run_of(0, 96, |i| 72 + i % 5)).data("bar_numbers", mode).data("bar_numbers_dy", dy));
        s.idle(4);
        let n: Vec<(String, f64)> = s.marks_of("barnum").iter().map(|m| (str_of(&m["name"]), num(&m["y1"]))).collect();
        let starts: Vec<String> = list(&s.pages()["systems"]).iter().skip(1).map(|l| (num(&l["m1"]) as i64).to_string()).collect();
        (n, starts, s.sent())
    };
    let (every, _, _) = at("", "-1.5");
    let (moved, starts, l1) = at("system", "-1.5");
    let (usual, _, l0) = at("system", "");
    assert!(moved.len() < every.len() && starts.iter().all(|s| moved.iter().any(|m| m.0.trim_start_matches(|c: char| !c.is_ascii_digit()) == s)), "each line's first: {moved:?} {starts:?}");
    assert!(moved.iter().zip(&usual).all(|(a, b)| near_by(b.1 - a.1, 1.5, 0.01)), "a space and a half up: {moved:?} {usual:?}");
    assert!(drawing(&l1) != drawing(&l0));
}

// ---- curves ----

#[test]
fn a_slur_from_a_note_across() {
    let _one = alone();
    // (the hands apart: the slur reaches from the lower staff, where its note is, to the upper one)
    let tall = |gaps: String| {
        let (mut rh, mut lh) = (vec![], vec![]);
        for b in 0..12i64 {
            let at = b * 4 * Q;
            rh.extend((0i64..).zip([55, 60, 64, 67]).map(|(k, p)| n(at + k * 240, at + (k + 1) * 240, p)));
            rh.push(n(at + Q, at + 4 * Q, 72));
            lh.push(n(at + Q, at + 4 * Q, 48));
        }
        let l = lines(project(vec![track("Piano", vec![]), track("R.H.", vec![item(0.0, 24.0, &rh).ccs(&[cc(0, 19, 127), cc(719, 19, 0)]).data("cross", "0:1 240:1")]).within(0),
                                   track("L.H.", vec![item(0.0, 24.0, &lh)]).within(0)]).data("line_gaps", &gaps)).remove(0);
        let first = of(&l, glyph::BLACK).into_iter().map(|h| h.0).fold(f64::MAX, f64::min);
        l.numbers("G").iter().filter_map(|g| {
            let of = |k: usize| g.iter().skip(1 + k).step_by(2).copied().fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
            let (x, y) = (of(0), of(1));
            (g[0] > 6.0 && x.0 >= first - 1.0 && x.0 < first + 4.0).then_some(y.1 - y.0)
        }).fold(0.0, f64::max)
    };
    let (flat, roomy) = (tall(String::new()), tall(format!("0:{}:0=3;", guid(2))));
    assert!(flat > 0.0 && roomy > flat + SP, "it reaches down to its note: {flat} mm tall, then {roomy}");
}

#[test]
fn curves_over_a_line_break() {
    let _one = alone();
    let (mut fl, mut vc, mut ccs) = (vec![], vec![], vec![]);
    for b in 0..24i64 {
        let s = b * 4 * Q;
        fl.extend([n(s + Q, s + 3 * Q, 89), n(s + 3 * Q, s + 5 * Q, 93)]);
        vc.extend([n(s + Q, s + 3 * Q, 36), n(s + 3 * Q, s + 5 * Q, 33)]);
        if b % 2 == 0 { ccs.extend([cc(s + 2 * Q, 19, 127), cc(s + 7 * Q - 1, 19, 0)]) }
    }
    let l = lines(project(vec![track("Flute", vec![item(0.0, 48.5, &fl).ccs(&ccs)]), track("Violoncello", vec![item(0.0, 48.5, &vc).ccs(&ccs)])]));
    assert!(l.len() > 1);
    let mut curves = 0;
    for l in &l[1..] {
        let (mut start, mut on, mut lefts) = (None, false, vec![]);
        for r in l.records() {
            match r[0] {
                "C" => on = white(&r),
                // (the paper over its names and header, drawn after the score)
                "R" if on && start.is_none() && r[1].parse() == Ok(0.0) => start = Some(r[3].parse::<f64>().unwrap()),
                "G" if !on => lefts.push(r[2..].iter().step_by(2).map(|v| v.parse::<f64>().unwrap()).fold(f64::MAX, f64::min)),
                _ => {}
            }
        }
        let start = start.expect("the paper before its bars");
        assert!(lefts.iter().all(|&x| x >= start - 1e-3), "none before the line's bars at {start}: {lefts:?}");
        curves += lefts.len();
    }
    assert!(curves > 0);
}

#[test]
fn how_close_lines_may_come() {
    let _one = alone();
    let s = Session::new(flute(48.0, &run_of(0, 96, |i| 64 + (i * 3) % 17)));
    s.idle(4);
    // (line 2 to line 1: where their notes meet, not their boxes)
    let room = num(&call!(ScoreCore_Spacing, json!({ "k": 2 })));
    assert!(room < -1.5, "{room}");
}

/// what the view is sent, dumped for windows/score_win's drawing (its tests/drawn_pixels.rs, examples/render and host):
/// the scene, each line it places by its id, the overlay, the view in the view's rect and that rect in the window
#[test]
fn what_the_view_is_sent_dumped() {
    let _one = alone();
    let s = Session::new(long().setting("page", "1").data("credit_title", "Symphony No. 1"));
    s.idle(4);
    let (dump, sent) = (s.dump(), s.sent());
    let (scene, overlay, view, rect, size) = s.win(|w| (w.scene.clone(), w.overlay.clone(), w.view, w.rect, (w.w, w.h)));
    assert!(!sent.is_empty() && dump.starts_with(&format!("@scene\n{scene}\n")), "the scene first");
    for l in &sent { assert!(dump.contains(&format!("\n@line {}\n{}\n", l.id, l.text)), "line {} with its drawing", l.id) }
    assert!(dump.contains(&format!("\n@overlay\n{overlay}\n")), "the overlay");
    assert!(dump.ends_with(&format!("\n@view {} {} {} {} {}\n@window {} {} {} {}\n", view[0], view[1], view[2], rect[2], rect[3], rect[0], rect[1], size.0, size.1)),
            "the view, then the window: {}", dump.lines().rev().take(2).collect::<Vec<_>>().join(" / "));
}
