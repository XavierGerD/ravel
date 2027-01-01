//! Beams dragged on the page: one moved across its notes flips their stems live and both ways, under the mouse, the
//! layout still, one undo step, the stems written; a beam across a piano's staves and its ends following the mouse on
//! lines folded closer or further apart; beams and flags whose notes all cross picked where they're drawn, their ends
//! dragged, kept with the staff that owns them.
use crate::common;
use common::*;

/// a flute's four 16ths
fn plain() -> Project { flute(8.0, &[n(0, 240, 60), n(240, 480, 62), n(480, 720, 64), n(720, 960, 65)]) }
/// a piano's four 16ths over a whole note, those at these ticks crossed to the lower staff (-1: to the upper), the
/// room by hand over its lower staff
fn piano(notes: &[N], cross: &str, gap: i32) -> Project {
    project(vec![track("Piano", vec![item(0.0, 8.0, notes).data("cross", cross)])]).data("line_gaps", &format!("0:{}:2={gap};", guid(0)))
}
fn sixteenths(ps: [i32; 4]) -> Vec<N> { ps.iter().enumerate().map(|(k, &p)| n(k as i64 * 240, (k as i64 + 1) * 240, p)).collect() }
fn session(p: Project) -> Session { let s = Session::new(p.setting("page", "1")); s.idle(1); s }

/// the beam (the one across the staves, if one is): its ends in the window, its first note's stem
fn beam(s: &Session, across: bool) -> (P, P, String, Value) {
    s.idle(1);
    let all = s.marks_of("beam");
    let m = if across { all.into_iter().find(|m| !m["bm"].is_null()).expect("a beam across the staves") } else { all.into_iter().next().expect("a beam") };
    let first = s.find(json!({ "staff": m["staff"], "tick": m["tick"] })).into_iter().next().unwrap();
    (s.anchor_screen(&m, 1), s.anchor_screen(&m, 2), str_of(&first["ev"]["stem"]), m)
}
/// the staves' tops, the lines' places and heights
fn laid_out(s: &Session) -> Vec<f64> {
    let h = num(&s.layout()["height"]);
    list(&s.layout()["staves"]).iter().map(|x| num(&x["top"])).chain(list(&s.pages()["systems"]).iter().flat_map(|sy| [num(&sy["y"]), sy["h"].as_f64().unwrap_or(h)])).collect()
}

#[test]
fn a_beam_moved_across_its_notes() {
    let _one = alone();
    let crossed = |gap: i32, cross: &str| piano(&[sixteenths([72, 74, 76, 77]), vec![n(0, 3840, 36)]].concat(), cross, gap);
    let cases = [("plain", plain()), ("crossed, +6", crossed(6, "0:1 240:1 480:1 720:1")), ("crossed, -6", crossed(-6, "0:1 240:1 480:1 720:1")),
                 ("mixed, +6", crossed(6, "240:1 720:1")), ("mixed, -6", crossed(-6, "240:1 720:1"))];
    for (what, p) in cases {
        let s = session(p);
        let before = laid_out(&s);
        let (a, b, initial, _) = beam(&s, false);
        let (x, y) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        s.click((x, y));
        assert_eq!(s.picked(), "beam", "{what}");
        let undos = s.undo().len();
        // (to the other side of its notes, then back, in one drag)
        let delta = 12.0 * s.space() * if initial == "up" { 1.0 } else { -1.0 };
        s.mouse((x, y), LMB);
        for (from, to) in [(0.0, delta), (delta, 0.0)] {
            for step in 1..=8 {
                let by = from + (to - from) * step as f64 / 8.0;
                s.mouse((x, y + by), LMB);
                let (a, b, ..) = beam(&s, false);
                assert_eq!(laid_out(&s), before, "{what}: the drag shifts nothing of the layout");
                assert!(((a.1 + b.1) / 2.0 - y - by).abs() < 2.0, "{what}: the beam under the mouse, no jump: {by} {a:?} {b:?}");
            }
            let want = if to != 0.0 { if initial == "up" { "down" } else { "up" } } else { initial.as_str() };
            assert_eq!(beam(&s, false).2, want, "{what}: the stems flipped as it crosses");
            s.idle(3);
            assert_eq!(beam(&s, false).2, want, "{what}: held still, it stays");
        }
        s.up();
        s.idle(1);
        assert_eq!((s.undo().len() - undos, s.h.undo_flags()), (1, 5), "{what}: one undo step");
        let kept = s.clip_data(0, 0, "notation");
        assert!(kept.contains(if initial == "up" { ":u" } else { ":d" }), "{what}: the stems written: {kept}");
        let (a, b, ..) = beam(&s, false);
        assert!(((a.1 + b.1) / 2.0 - y).abs() < 2.0, "{what}: where it was let go");
    }
}

#[test]
fn a_beam_across_the_staves_follows_the_mouse() {
    let _one = alone();
    for gap in [-6, 0, 6] {
        let s = session(piano(&[sixteenths([72, 74, 76, 77]), vec![n(0, 3840, 36)]].concat(), "240:1 720:1", gap));
        let (a0, b0, _, m) = beam(&s, true);
        // (clicked past its middle: there, a crossed note's head is drawn over it on the staves further apart)
        let h: Vec<f64> = list(&m["hit"]).iter().map(num).collect();
        let t = 0.65;
        let mid = s.placed().beam_screen(&m, s.drawn_staff(&m), h[0] + (h[2] - h[0]) * t, h[1] + (h[3] - h[1]) * t, t);
        s.click(mid);
        assert_eq!(s.picked(), "beam", "gap {gap}");
        // (a slanting drag of its body moves its height; each frame held, not only when let go)
        let delta = 18.0;
        s.mouse(mid, LMB);
        for step in 1..=4 {
            let by = delta * step as f64 / 4.0;
            s.mouse((mid.0 + step as f64 * 8.0, mid.1 + by), LMB);
            let (a, b, ..) = beam(&s, true);
            assert!((a.1 - a0.1 - by).abs() < 1.5 && (b.1 - b0.1 - by).abs() < 1.5, "gap {gap}: the beam held: {a0:?} {b0:?} {a:?} {b:?} {by}");
        }
        s.up();
        s.idle(1);
        let (a1, b1, ..) = beam(&s, true);
        assert!((a1.1 - a0.1 - delta).abs() < 1.5 && (b1.1 - b0.1 - delta).abs() < 1.5, "gap {gap}: the whole beam moved");
        s.drag(b1, (b1.0, b1.1 - 12.0));
        let (a2, b2, ..) = beam(&s, true);
        assert!((a2.1 - a1.1).abs() < 1.5 && (b2.1 - b1.1 + 12.0).abs() < 1.5, "gap {gap}: its last end dragged alone, the first kept: {a1:?} {b1:?} {a2:?} {b2:?}");
        assert_eq!(s.undo()[s.undo().len() - 2..], ["move beam", "move beam"]);
    }
}

#[test]
fn crossed_beams_and_flags_picked_where_drawn() {
    let _one = alone();
    // (the whole group crossed: down to the lower staff, its owner the upper; or up, its owner the lower)
    let down = [sixteenths([72, 74, 76, 77]), vec![n(1920, 2400, 72), n(0, 3840, 36)]].concat();
    let up = [sixteenths([48, 50, 52, 53]), vec![n(1920, 2400, 48), n(0, 3840, 72)]].concat();
    for (dir, notes, cross, owner) in [("down", &down, "0:1 240:1 480:1 720:1 1920:1", "upper"), ("up", &up, "0:-1 240:-1 480:-1 720:-1 1920:-1", "lower")] {
        for gap in [-6, 6] {
            for kind in ["beam", "flag"] {
                let s = session(piano(notes, cross, gap));
                let m = s.marks_of(kind).into_iter().next().unwrap_or_else(|| panic!("no {kind}"));
                assert!(m["bm"].is_null());
                s.click(s.beam_middle(&m));
                assert_eq!(s.picked(), kind, "{dir} {gap}: a crossed {kind} picked where it's drawn");
                let at = s.anchor_screen(&m, 1);
                s.drag(at, (at.0, at.1 + 9.0));
                assert_eq!(s.last_undo(), if kind == "beam" { "move beam" } else { "move stem" }, "{dir} {gap}: its end dragged where it's drawn");
                assert!(!s.track_data(0, &format!("marks_dy_{owner}")).is_empty(), "{dir} {gap}: kept with the staff that owns it");
            }
        }
    }
}
