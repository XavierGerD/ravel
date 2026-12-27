//! Repeats (ROADMAP 71): repeat barlines, endings, segno, coda and D.S. put from a bar's menu, drawn, clicked,
//! deleted, undone, and followed in playback (the host's clock moved a tenth of a second a frame).
mod common;
use common::draw::{Kind, Op};
use common::*;

/// eight bars of two seconds: the flute plays all but bars 5 to 8, two staves
fn session() -> Session {
    let notes: Vec<N> = (0..4).map(|b| n(b * 3840, (b + 1) * 3840, 72 + b as i32)).collect();
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 16.0, &notes)]), track("Oboe", vec![item(0.0, 16.0, &[])])]).setting("page", "1"));
    s.idle(3);
    s
}
fn act(s: &Session, name: &str, facts: Value) -> Vec<String> { let n = s.undo().len(); s.act(name, facts); s.idle(2); s.undo()[n..].to_vec() }
fn put(s: &Session, what: &str, m1: i64, m2: i64) -> Vec<String> { act(s, "repeat_sign", json!({ "what": what, "m1": m1, "m2": m2 })) }
fn kept(s: &Session) -> String { s.data("repeats") }
/// the steps a doing adds
fn steps(s: &Session, f: impl FnOnce()) -> Vec<String> { let n = s.undo().len(); f(); s.idle(2); s.undo()[n..].to_vec() }

/// what the pages show: the repeats' glyphs and the texts over the staves (what, x, y: a glyph's foot, a text's
/// middle), the thick lines (x, y)
struct Drawn { glyphs: Vec<(&'static str, f64, f64)>, texts: Vec<(String, f64, f64)>, thick: Vec<(f64, f64)> }
fn drawn(s: &Session) -> Drawn {
    let sp = s.space();
    let ops: Vec<Op> = s.ops().into_iter().filter(|o| !o.over).collect();
    let sign = |g: &str| match g { "\u{e1e7}" => Some("dot"), "\u{e047}" => Some("segno"), "\u{e048}" => Some("coda"), _ => None };
    Drawn {
        glyphs: ops.iter().filter(|o| o.is_music()).filter_map(|o| Some((sign(&o.s)?, o.x, o.base()))).collect(),
        texts: ops.iter().filter(|o| o.is(Kind::Text) && ["1.", "2.", "To Coda", "D.S. al Coda"].contains(&o.s.as_str())).map(|o| (o.s.clone(), o.x, o.y + o.size / 2.0)).collect(),
        thick: ops.iter().filter(|o| o.is(Kind::Rect) && o.h > 3.5 * sp && o.h < 5.0 * sp && o.w > 0.3 * sp && o.w < 0.7 * sp).map(|o| (o.x, o.y)).collect(),
    }
}
/// the repeat signs to be clicked, by (name, bar): their mark
fn signs(s: &Session) -> std::collections::BTreeMap<(String, i64), Value> {
    s.idle(1);
    s.marks_of("repeat").into_iter().map(|m| ((str_of(&m["name"]), num(&m["bar"]) as i64), m)).collect()
}
fn key(name: &str, bar: i64) -> (String, i64) { (name.into(), bar) }
/// a mark's box on the screen
fn bx(s: &Session, m: &Value) -> [f64; 4] {
    let p = s.placed();
    let (a, b) = (p.mark_screen(m, num(&m["x1"]), num(&m["y1"])), p.mark_screen(m, num(&m["x2"]), num(&m["y2"])));
    [a.0, a.1, b.0, b.1]
}
/// the mark selected: its kind and label
fn sel(s: &Session) -> String {
    let i = &s.st()["sel_mark"];
    if i.is_null() { return String::new() }
    s.marks(json!({})).into_iter().find(|m| &m["i"] == i).map(|m| format!("{} {}", str_of(&m["kind"]), str_of(&m["label"]))).unwrap_or_default()
}
fn right(s: &Session, at: P) -> String { s.menu_text(at) }

#[test]
fn repeats() {
    let _one = alone();
    let s = session();
    let before = drawn(&s);
    assert!(before.thick.len() == 2 && before.glyphs.is_empty() && before.texts.is_empty(), "nothing to start with: the last barline alone");
    let got = (put(&s, "both", 1, 2), kept(&s));
    let d = drawn(&s);
    let mut dots: Vec<i64> = d.glyphs.iter().filter(|g| g.0 == "dot").map(|g| g.1.round() as i64).collect();
    dots.sort();
    dots.dedup();
    let mut xs: Vec<f64> = d.thick.iter().map(|t| t.0).collect();
    xs.sort_by(f64::total_cmp);
    assert!(got == (vec!["repeats".to_string()], "1:start;2:end2;".into()) && d.thick.len() == 6 && d.glyphs.len() == 8 && dots.len() == 2
            && xs[0] < dots[0] as f64 && dots[0] < dots[1] && (dots[1] as f64) < xs[2],
            "bars 2 and 3 repeated: a thick line and dots inside at each end, on both staves: {got:?} {:?} {dots:?}", d.thick);
    for (what, m) in [("ending1", 2), ("ending2", 3), ("segno", 0), ("ds al coda", 4), ("tocoda", 1), ("coda", 6)] { put(&s, what, m, m); }
    let d = drawn(&s);
    let mut texts: Vec<&str> = d.texts.iter().map(|t| t.0.as_str()).collect();
    texts.sort();
    let mut others: Vec<&str> = d.glyphs.iter().map(|g| g.0).filter(|g| *g != "dot").collect();
    others.sort();
    let top = d.thick.iter().map(|t| t.1).fold(f64::MAX, f64::min);
    assert!(texts == ["1.", "2.", "D.S. al Coda", "To Coda"] && others == ["coda", "segno"] && d.texts.iter().all(|t| t.2 < top),
            "endings, segno, To Coda, D.S. al Coda and coda written over the top staff: {texts:?} {others:?}");
    assert_eq!(kept(&s), "0:segno;1:start,tocoda;2:end2,ending1*1;3:ending2*1;4:ds al coda;6:coda;", "...kept with the project");
    let order = kept(&s);

    // ---- the signs themselves clicked ----
    let g = signs(&s);
    let on = |n: &str| match n { "segno" => key("segno", 0), "coda" => key("coda", 6), "To Coda" => key("tocoda", 1), "D.S. al Coda" => key("jump", 4), "1." => key("ending", 2), _ => key("ending", 3) };
    let inside: Vec<(String, f64, f64, [f64; 4])> = d.glyphs.iter().filter(|g| g.0 != "dot").map(|g| (g.0.to_string(), g.1 + 1.0, g.2 - 1.0)).chain(d.texts.iter().map(|t| (t.0.clone(), t.1 + 1.0, t.2)))
        .map(|(n, x, y)| { let b = bx(&s, &g[&on(match n.as_str() { "segno" => "segno", "coda" => "coda", m => m })]); (n, x, y, b) }).collect();
    assert!(inside.len() == 6 && inside.iter().all(|(_, x, y, b)| b[0] <= *x && *x <= b[2] && b[1] <= *y && *y <= b[3]), "the boxes are where the signs are drawn: {inside:?}");
    for k in [key("start", 1), key("end", 2)] {
        let b = bx(&s, &g[&k]);
        let lines = d.thick.iter().filter(|(x, y)| b[0] <= *x && *x <= b[2] && b[1] - 1.0 <= *y && *y <= b[3]).count();
        let dots = d.glyphs.iter().filter(|(n, x, y)| *n == "dot" && b[0] <= *x && *x <= b[2] && b[1] <= *y && *y <= b[3]).count();
        assert_eq!((lines, dots), (2, 4), "...the repeats' round their thick lines and dots, down both staves: {k:?} {b:?}");
    }
    assert_eq!(g.keys().cloned().collect::<Vec<_>>(), [key("coda", 6), key("end", 2), key("ending", 2), key("ending", 3), key("jump", 4), key("segno", 0), key("start", 1), key("tocoda", 1)],
               "each sign one to be clicked");
    for (k, label) in [(key("segno", 0), "segno"), (key("coda", 6), "coda"), (key("tocoda", 1), "To Coda"), (key("jump", 4), "D.S. al Coda"), (key("end", 2), "repeat end")] {
        let was = kept(&s);
        s.click(s.mark_center(&signs(&s)[&k]));
        let picked = sel(&s);
        let st = steps(&s, || s.keys(&[DELETE]));
        let gone = !signs(&s).contains_key(&k) && was != kept(&s);
        let after = sel(&s);
        s.keys(&[26]);
        s.idle(2);
        assert!(picked == format!("repeat {label}") && st == [format!("delete {label}")] && gone && after.is_empty() && kept(&s) == was,
                "{label} clicked, deleted alone, undone: {picked} {st:?} {gone} {after}");
    }
    let g = signs(&s);
    let b = bx(&s, &g[&key("ending", 2)]);
    s.click((b[0] + 6.0, b[1] + 0.6 * (b[3] - b[1])));
    assert_eq!(sel(&s), "repeat 1st ending", "an ending clicked under its line");
    // (its thick line, on a staff: the barline there is taken too, dragged for the bar's width as before)
    let xe = bx(&s, &g[&key("end", 2)])[2] - 0.1 * s.space();
    let at = (xe, top + 8.0);
    s.click(at);
    assert_eq!((sel(&s), s.st()["sel_barline"]["m"].as_i64()), ("repeat repeat end".into(), Some(2)), "a repeat's thick line clicked: the sign and the barline");
    assert!(steps(&s, || s.drag(at, (at.0 + 40.0, at.1))) == ["bar width"] && kept(&s) == order, "...dragged: the bar's width");
    s.keys(&[26]);
    s.idle(2);
    let c = s.mark_center(&signs(&s)[&key("jump", 4)]);
    assert!(steps(&s, || s.drag(c, (c.0 + 60.0, c.1 + 30.0))).is_empty() && kept(&s) == order, "a sign dragged: it stays");

    let g = signs(&s);
    let menus = [right(&s, s.mark_center(&g[&key("end", 2)])), right(&s, s.mark_center(&g[&key("segno", 0)])), right(&s, at)];
    assert!(menus[0].starts_with("Delete repeat end\tDelete|>Times played|!2|3") && menus[0].contains("|>Repeats|") && !menus[0].contains("Hide")
            && menus[1].starts_with("Delete segno\tDelete||>Repeats|") && menus[2].starts_with("Delete repeat end\tDelete|>Times played|") && menus[2].contains("spaces it"),
            "right-clicked: deleted, its times played, the repeats of its bar; on a staff the barline's too: {menus:?}");
    s.menu(s.mark_center(&signs(&s)[&key("end", 2)]), Pick::At(3));     // (played 3 times)
    s.idle(2);
    assert!(signs(&s).contains_key(&key("times", 2)) && kept(&s).contains("end3"), "...played three times: 3x written, one to be clicked: {}", kept(&s));
    s.click(s.mark_center(&signs(&s)[&key("times", 2)]));
    s.keys(&[DELETE]);
    s.idle(2);
    assert_eq!(kept(&s), order, "...3x deleted: played twice");
    s.keys(&[ESC]);
    s.idle(1);

    // ---- played: bar 1, 2, 3, 2, 4, 5, then from the segno 1, 2, the coda 7, 8 ----
    // (the window's clock: a tenth of a second a frame; what's played pulled from the host as it goes)
    s.win(|w| w.still = true);
    s.h.set_edit_cursor(0.0, false, false);
    s.h.play();
    s.h.set_edit_cursor(3.0, false, false);
    let mut played: Vec<i64> = vec![];
    for _ in 0..230 {
        let at = s.h.play_cursor().unwrap();
        let b = (at / 2.0).floor() as i64 + 1;
        if played.last() != Some(&b) { played.push(b) }
        if at >= 15.8 { break }
        s.win(|w| w.now += 0.1);
        s.idle(1);
        s.h.pull(0.2);                      // (what an audio device would ask for: the jumps asked made there)
    }
    s.h.stop();
    s.win(|w| w.still = false);
    assert_eq!((played, s.h.edit_cursor()), (vec![1, 2, 3, 2, 4, 5, 1, 2, 7, 8], Some(3.0)), "played: the repeat, its endings, D.S. al Coda, the coda; the edit cursor stays");
    s.idle(2);

    s.h.project_set_bytes("ScoreEditor", "part", guid(1).as_bytes());
    s.idle(2);
    let multi: Vec<(usize, i64)> = list(&s.layout()["measures"]).iter().enumerate().filter_map(|(i, m)| Some((i + 1, m["multi"].as_i64().filter(|n| *n > 0)?))).collect();
    assert_eq!(multi, [(7, 2)], "in a part: a multi-bar rest ends where something is written");
    s.h.project_set_bytes("ScoreEditor", "part", b"");
    s.idle(2);
    act(&s, "unmeasured", json!({ "m1": 4, "m2": 5 }));
    assert!(["0:segno;1:start,tocoda;2:end2,ending1*1;3:ending2*1;5:coda;", "0:segno;1:start,tocoda;2:end2,ending1*1;3:ending2*1;4:ds al coda;5:coda;"].contains(&kept(&s).as_str()),
            "two bars made one: the coda with its bar, D.S. at the end of its own: {}", kept(&s));
    s.keys(&[26]);
    s.idle(2);
    assert_eq!(kept(&s), order, "undone");
    assert_eq!((put(&s, "none", 0, 7), kept(&s), drawn(&s).texts.len()), (vec!["repeats".to_string()], String::new(), 0), "taken off");
}
