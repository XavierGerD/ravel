//! The editor's window: what it opens on, its ribbon and menus, when it draws, the zoom, the palette, and what its
//! native view is sent and tells it (the wheel, a drag, following playback).
use crate::common;
use common::draw::{colour, glyph, Kind, Op};
use common::*;

const NAMES: [&str; 5] = ["Violins I", "Violas", "Cellos", "Piano", "Strings"];
/// the ribbon's height, the palette's width
const TOOLBAR: f64 = 94.0;
const PALETTE: f64 = 80.0;

fn names(s: &Session) -> Vec<String> { s.texts().into_iter().filter(|o| NAMES.contains(&o.s.as_str())).map(|o| o.s).collect() }
fn shows(s: &Session, text: &str) -> bool { s.texts().iter().any(|o| o.s.contains(text)) }

#[test]
fn every_midi_track_is_shown() {
    let _one = alone();
    // (in the project's order, its folder without a staff; the first notes selected, or none)
    let s = Session::new(orchestra());
    s.idle(3);
    assert_eq!(names(&s)[..4], ["Violins I", "Violas", "Cellos", "Piano"]);
    assert_eq!(names(&s).len(), 4, "a name each, on the first line");
    assert!(s.count_glyph(glyph::BLACK) + s.count_glyph(glyph::HALF) >= 19);
    assert_eq!((s.message(), s.win(|w| w.console.clone())), (None, String::new()));
    drop(s);
    // (a project saved following REAPER's selected tracks, a view since taken out)
    let s = Session::new(orchestra().data("view", "selected"));
    assert_eq!(names(&s), ["Violins I", "Violas", "Cellos", "Piano"]);
}

#[test]
fn nothing_to_show() {
    let _one = alone();
    let s = Session::new(project(vec![track("Audio", vec![])]));
    assert!(shows(&s, "Audio") && !shows(&s, "No instrument tracks"), "a track with nothing on it is shown");
    drop(s);
    let s = Session::new(project(vec![]));
    assert!(shows(&s, "No instrument tracks"), "an empty project says so");
}

#[test]
fn clicks_and_keys() {
    let _one = alone();
    let s = Session::new(orchestra());
    s.win(|w| (w.mx, w.my, w.wheel) = (600.0, 264.0, -240.0));
    s.idle(2);
    s.win(|w| (w.cap, w.wheel) = (CTRL, 120.0));
    s.frame();
    s.up();
    s.click(s.bar_point_at(3, 0.6, 4, 2.0));
    assert!(s.h.edit_cursor().unwrap() > 0.0, "a click moves the edit cursor");
    s.keys(&['+' as i64, '-' as i64, 'f' as i64, RIGHT, 1_752_132_965, ' ' as i64]);
    assert_eq!(s.win(|w| w.commands.last().copied()), Some(40044), "space: Transport: Play/stop");
    s.win(|w| w.commands.clear());
    // the names' menu: the key and the clef, kept with the staff clicked's track
    let p = (s.names_x(), s.staff_tops()[1] + 2.0 * num(&s.st()["sp"]));
    s.menu(p, 4);
    let menu = s.win(|w| w.last_menu.clone());
    assert!(menu.contains("Key signature") && menu.contains("Clef"), "{menu}");
    assert!(!s.track_data(2, "key").is_empty() && s.track_data(1, "key").is_empty(), "the violas' key");
    s.h.play();
    s.idle(5);
    assert_eq!(s.message(), None);
}

#[test]
fn the_ribbon() {
    let _one = alone();
    let s = Session::new(orchestra());
    let labels: Vec<String> = s.texts().into_iter().filter(|o| o.y < TOOLBAR).map(|o| o.s).collect();
    for l in ["View", "Score", "Page setup"] { assert!(labels.iter().any(|x| x == l), "{l} in {labels:?}") }
    for l in ["Grid", "Note input", "Page mode", "Tracks"] { assert!(!labels.iter().any(|x| x.starts_with(l)), "no {l} in {labels:?}") }
    s.tab_menu("score", 0);
    let menu = s.win(|w| w.last_menu.clone());
    for item in ["Title, subtitle", "Export"] { assert!(menu.contains(item), "{item} in {menu}") }
    for item in ["Time signature", "Smooth", "Play staccato notes short", "Fix overlapping notes", "Share dynamics and pedal", "Link score and MIDI"] { assert!(!menu.contains(item), "no {item} in {menu}") }
    s.tab_menu("layout", 0);
    let menu = s.win(|w| w.last_menu.clone());
    for item in ["Note spacing", "Fit to window"] { assert!(!menu.contains(item), "no {item} in {menu}") }
    drop(s);
    // (the old setting for every score's spacing: read no more)
    let s = Session::new(orchestra().data("note_spacing", "1.3"));
    let wide = num(&s.layout()["width"]);
    drop(s);
    assert_eq!(wide, num(&Session::new(orchestra()).layout()["width"]));
}

/// the Link mode's button: its label, the dot before it
fn link(s: &Session) -> (Op, Op) {
    let ops = s.ops();
    let label = ops.iter().find(|o| o.is(Kind::Text) && o.y < 40.0 && o.s.starts_with("Link: ")).expect("its button").clone();
    // (nearest the label: the button's corners are circles too)
    let dot = ops.iter().filter(|o| o.is(Kind::Circle) && o.y < 40.0 && o.x < label.x && o.x > label.x - 30.0).max_by(|a, b| a.x.total_cmp(&b.x)).expect("its dot").clone();
    (label, dot)
}
#[test]
fn the_link_button() {
    let _one = alone();
    for (kept, label, c) in [("", "Link: Bidirectional", "red"), ("push", "Link: Push", "yellow"), ("pull", "Link: Pull", "yellow"), ("off", "Link: Off", "accent_300"),
                             ("both", "Link: Bidirectional", "red"), ("PUSH", "Link: Bidirectional", "red")] {
        let s = Session::new(if kept.is_empty() { orchestra() } else { orchestra().setting("link", kept) });
        let (l, dot) = link(&s);
        assert_eq!(l.s, label, "{kept:?} kept");
        assert!(dot.coloured(colour(c)), "{kept:?}: {:?}, not {c}", dot.colour());
    }
    let s = Session::new(orchestra());
    let press = |pick: usize| { let (l, _) = link(&s); s.win(|w| w.menu = pick.into()); s.click((l.x + 10.0, 15.0)) };
    press(0);
    assert_eq!(s.win(|w| w.last_menu.clone()), "Off|Push (score to MIDI)|Pull (MIDI to score)|!Bidirectional");
    assert_eq!(s.setting("link"), "");
    press(1);
    assert_eq!((s.setting("link").as_str(), link(&s).0.s.as_str()), ("off", "Link: Off"));
    press(4);
    assert_eq!((s.setting("link").as_str(), link(&s).0.s.as_str()), ("", "Link: Bidirectional"), "the default: none kept, its label at once");
}

#[test]
fn drawn_only_when_something_changes() {
    let _one = alone();
    let s = Session::new(orchestra());
    s.idle(4);
    s.win(|w| w.still = true);
    assert_eq!(s.draws(|_| ()), 0, "idle");
    assert_eq!(s.draws(|s| s.win(|w| w.mx = 300.0)), 1, "the mouse over the ribbon");
    s.win(|w| (w.mx, w.my) = (600.0, 364.0));
    s.idle(4);
    assert_eq!(s.draws(|s| s.win(|w| (w.mx, w.my) = (650.0, 384.0))), 0, "the mouse moving over the score");
    assert_eq!(s.draws(|s| { s.h.track_set(s.track(1), "Other.thing", "1"); }), 0, "the project changed, not the music");
    assert_eq!(s.draws(|s| s.h.play()), 1, "playing");
    assert_eq!(s.draws(|s| s.win(|w| w.now += 0.5)), 1, "the play cursor moved");
    assert_eq!(s.draws(|s| s.h.stop()), 1, "stopped");
}

#[test]
fn the_window_s_place() {
    let _one = alone();
    let h = Session::new(orchestra()).close();
    assert_eq!(h.setting_get("ScoreEditor", "window").as_deref(), Some("0 120 120 1000 420"), "kept when it closes");
    for (kept, what) in [("0 0 0 0 0", "an empty saved place: a usable size"), ("0 5000 3000 800 400", "off the screen: on it"), ("", "the first time: floating")] {
        let s = Session::new(if kept.is_empty() { orchestra() } else { orchestra().setting("window", kept) });
        let o = s.win(|w| w.opened.clone());
        let v = |k: &str| num(&o[k]);
        assert!(v("w") >= 300.0 && v("h") >= 150.0 && (0.0..1820.0).contains(&v("x")) && (0.0..960.0).contains(&v("y")), "{what}: {o}");
        if kept.is_empty() { assert_eq!(o["dock"], 0, "{what}") }
    }
}

#[test]
fn the_view_menu() {
    let _one = alone();
    let s = Session::new(orchestra());
    s.tab_menu("view", 0);
    let menu = s.win(|w| w.last_menu.clone());
    for item in ["Smooth", "drawn on the GPU", "Open at startup", "Button in REAPER"] { assert!(!menu.contains(item), "no {item} in {menu}") }
    // (Settings: open at startup turned off; no button in REAPER's toolbar to be had there)
    s.settings_click("autostart");
    assert_eq!(s.setting("autostart"), "0");
    assert!(!list(&s.st()["settings"]["items"]).iter().any(|i| i == "toolbar_button"));
    // (the Shortcuts panel's first row: REAPER's dialog for the editor's shortcut)
    s.settings_click("shortcuts");
    let p = s.st()["shortcuts"].clone();
    let row = list(&p["ids"]).iter().position(|i| i == "toggle").expect("REAPER's row") as u64 + 1;
    let c = list(&p["cells"]).into_iter().find(|c| c["row"] == row && c["col"] == "k1").expect("its key, to be pressed");
    s.click((num(&c["x"]) + num(&c["w"]) / 2.0, num(&c["y"]) + num(&c["h"]) / 2.0));
    assert_eq!(s.win(|w| w.shortcut_for), Some(CMD));
    drop(s);
    // the button in REAPER's toolbar, where the extension has it, with Ravel's icon where REAPER finds it
    let res = std::env::temp_dir().join(format!("ravel-toolbar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&res);
    std::fs::create_dir_all(&res).unwrap();
    let icons = ["", "150/", "200/"].map(|f| res.join(format!("Data/toolbar_icons/{f}ravel.png")));
    let s = Session::with(orchestra(), |w, _| { w.toolbar = Some(String::new()); w.resources = res.to_str().unwrap().into() });
    s.settings_click("toolbar_button");
    assert_eq!((s.win(|w| w.toolbar.clone().unwrap()).as_str(), s.setting("toolbar_button").as_str()), ("55555- ", "0"));
    s.settings_click("toolbar_button");
    assert_eq!((s.win(|w| w.toolbar.clone().unwrap()).as_str(), s.setting("toolbar_button").as_str()), ("55555- 55555+ ", "1"));
    for at in &icons { assert!(std::fs::read(at).is_ok_and(|png| png.starts_with(b"\x89PNG")), "{}", at.display()) }
    drop(s);
    let _ = std::fs::remove_dir_all(&res);
}

#[test]
fn the_bar_menu() {
    let _one = alone();
    let after = |pick: &str, typed: Option<&str>| {
        let s = Session::new(orchestra());
        if let Some(t) = typed { s.type_in(t) }
        // (bar 2 of the piano, which has no notes there)
        s.menu(s.bar_point_at(2, 0.85, 4, 1.0), pick);
        s
    };
    let markers = |s: &Session| (0..s.h.tempo_count().unwrap()).map(|i| s.h.tempo_marker(i).unwrap()).collect::<Vec<_>>();
    let s = after("Time signature at bar 2>3/4", None);
    let m = markers(&s);
    assert!(m.len() == 1 && (m[0].num, m[0].den) == (3, 4) && m[0].time > 0.0, "3/4 from the bar clicked: {m:?}");
    let s = after("Tempo at bar 2...", Some("q|90"));
    let m = markers(&s);
    assert!(m.len() == 1 && near(m[0].bpm, 90.0), "{m:?}");
    let s = after("Time signature at bar 2>Other...", Some("7/8"));
    let m = markers(&s);
    assert!(m.len() == 1 && (m[0].num, m[0].den) == (7, 8), "{m:?}");
    let s = after("G major / E minor", None);
    assert!(s.data("keys").ends_with(":1"), "{}", s.data("keys"));
    let s = after("Time signature at bar 2>Other...", Some("7/5"));
    assert!(markers(&s).is_empty() && shows(&s, "Write the time signature"), "a bad one refused, said why");
}

// ---- the zoom ----

/// ten tracks, 40 bars, the edit cursor at bar 31
fn tall() -> Project {
    let notes: Vec<N> = (0..160).map(|i| n(i * Q, (i + 1) * Q, 60 + (i % 12) as i32)).collect();
    project((1..=10).map(|k| track(&format!("Track {k}"), vec![item(0.0, 80.0, &notes)])).collect())
}
fn at_bar_31(p: Project, before: impl FnOnce(&mut Window)) -> Session {
    let s = Session::with(p, |w, h| { h.set_edit_cursor(60.0, false, false); before(w) });
    s.idle(3);
    s
}
fn edit_cursor(s: &Session) -> Op { s.ops().into_iter().find(|o| o.is(Kind::Rect) && o.coloured([0.5; 3]) && near(o.c[3], 0.8)).expect("the edit cursor drawn") }
fn space(s: &Session) -> f64 { s.setting("space").parse().unwrap() }

#[test]
fn zooming_keeps_the_point_under_the_mouse() {
    let _one = alone();
    let by = |what: &str, ratio: f64, zoom: &dyn Fn(&Session, f64, f64)| {
        let s = at_bar_31(tall(), |w| w.pinch = Some(1.0));
        let cur = edit_cursor(&s);
        let r = s.win(|w| w.rect.map(f64::from));
        assert!(cur.x >= r[0] && cur.x <= r[0] + r[2] && cur.y >= r[1] && cur.y <= r[1] + r[3], "it opens with the edit cursor in view: {cur:?} in {r:?}");
        let (mx, my) = (cur.x, 400.0);
        s.win(|w| (w.mx, w.my) = (mx, my));
        zoom(&s, mx, my);
        s.up();
        s.idle(3);
        let new = edit_cursor(&s);
        assert!((new.x - mx).abs() <= 1.5 && ((new.y - my) - (cur.y - my) * ratio).abs() <= 2.0, "{what}: at {}, {}, not {mx}, {}", new.x, new.y, my + (cur.y - my) * ratio);
        s
    };
    by("Ctrl+wheel", 1.1, &|s, _, _| { s.win(|w| (w.cap, w.wheel) = (CTRL, 120.0)); s.frame() ; });
    by("+", 1.15, &|s, _, _| s.typed("+"));
    let s = by("a trackpad's pinch", 1.1, &|s, _, _| { s.win(|w| w.pinch = Some(1.1)); s.frame(); });
    assert!(near(space(&s), 9.9) && s.win(|w| w.pinches) >= 8, "read every frame, nothing zoomed without one: {}", space(&s));
}

#[test]
fn zoomed_far_out() {
    let _one = alone();
    let s = Session::with(orchestra(), |w, _| w.pinch = Some(0.01));
    s.idle(3);
    assert!(near(space(&s), 1.5), "down to 1.5 points a space, no further: {}", space(&s));
    let ops = s.ops();
    assert!(ops.iter().any(|o| !o.over && o.is(Kind::Rect) && o.h < 1.5 && o.w > 50.0 && o.y > TOOLBAR), "the staff lines still there");
    assert!(!ops.iter().any(|o| o.is(Kind::Text) && o.face == "Edwin" && o.italic && o.size < 4.5), "text too small to read left out");
}

#[test]
fn retina() {
    let _one = alone();
    let one = edit_cursor(&at_bar_31(tall(), |_| ()));
    let two = |w: &mut Window| (w.scale, w.w, w.h) = (2.0, 2200.0, 1120.0);
    let s = at_bar_31(tall(), two);
    let (cur, ops) = (edit_cursor(&s), s.shown());
    let bar = ops.iter().find(|o| o.over && o.is(Kind::Rect) && (o.x, o.y, o.w) == (0.0, 0.0, 2200.0) && o.h < 300.0).expect("the ribbon");
    assert_eq!(bar.h, 2.0 * TOOLBAR);
    assert!((cur.x - 2.0 * one.x).abs() <= 3.0 && (cur.y - 2.0 * one.y).abs() <= 3.0, "{cur:?}, twice {one:?}");
    s.win(|w| (w.mx, w.my, w.cap, w.wheel) = (cur.x, 800.0, CTRL, 120.0));
    s.frame();
    s.up();
    s.idle(2);
    assert!(near(space(&s), 9.9), "the zoom kept in points: {}", space(&s));
}

#[test]
fn the_palette() {
    let _one = alone();
    for scale in [1.0, 2.0] {
        let s = Session::with(tall(), |w, _| (w.scale, w.w, w.h) = (scale, 1100.0 * scale, 560.0 * scale));
        let ops: Vec<Op> = s.ops().into_iter().filter(|o| o.x < PALETTE * scale).collect();
        let dyns: Vec<&Op> = ops.iter().filter(|o| o.is(Kind::Text) && o.face == "Leland Text").collect();
        assert_eq!(dyns.len(), 10, "its dynamics, at {scale}");
        for (i, o) in dyns.iter().enumerate() {
            assert!((o.size - dyns[0].size).abs() < 0.01, "all at one size: {o:?}");
            assert_eq!(o.x < PALETTE * scale / 2.0, i % 2 == 0, "in two columns: {o:?}");
        }
        // the values' icons: the stem on its head's right edge, in its button (two a row)
        let heads: Vec<&Op> = ops.iter().filter(|o| o.is_music() && [glyph::BLACK, glyph::HALF].contains(&o.s.as_str()) && o.y < (TOOLBAR + 150.0) * scale).collect();
        assert_eq!(heads.len(), 6, "at {scale}");
        let stems: Vec<&Op> = ops.iter().filter(|o| o.is(Kind::Rect) && o.w <= 2.0 * scale && o.h > 6.0 * scale).collect();
        for hd in heads {
            let foot = |st: &&&Op| ((st.y + st.h - hd.base()).abs() * 1000.0) as i64;
            let st = stems.iter().filter(|st| st.x >= hd.x && st.x <= hd.x + hd.size).min_by_key(foot).expect("a stem");
            let right = hd.x + (score_core::glyphs::glyph("noteheadBlack").x1 / 4.0 * hd.size + 0.5).floor();
            assert_eq!(st.x + st.w, right, "on its head's edge, at {scale}: {st:?} {hd:?}");
            let first = (TOOLBAR + 6.0) * scale;
            let top = first + ((st.y - first) / (30.0 * scale)).floor() * 30.0 * scale;
            assert!(st.y >= top && st.y + st.h + 0.6 * hd.size / 4.0 <= top + 27.0 * scale, "in its button, at {scale}: {st:?}");
        }
    }
}

// ---- what the native view is sent ----

/// a flute, 24 bars of quarters
fn long() -> Project { flute(48.0, &(1..=96).map(|i| n((i - 1) * Q, i * Q, 60 + ((i * 5) % 12) as i32)).collect::<Vec<_>>()) }
fn overlay(s: &Session) -> String { s.win(|w| w.overlay.clone()) }
/// the edit cursor on its page, as the view was sent it
fn cursor_sent(s: &Session) -> String { overlay(s).lines().find(|l| l.starts_with("R ")).unwrap_or("").to_string() }

#[test]
fn what_the_view_is_sent() {
    let _one = alone();
    let s = Session::new(long());
    s.h.set_edit_cursor(6.2, false, false);
    s.idle(3);
    let (r, w, h) = s.win(|w| (w.rect, w.w as i32, w.h as i32));
    assert!(r[0] >= 0 && r[1] > 0 && r[0] + r[2] == w && r[1] + r[3] == h, "over the score's part of the window: {r:?}");
    let scene = s.win(|w| w.scene.clone());
    let head: Vec<&str> = scene.lines().next().unwrap().split(' ').collect();
    assert_eq!(head[..4], ["G", "1", "210.0000", "297.0000"], "an A4 page, in mm");
    let sent = s.sent();
    assert!(sent.len() >= 4, "its lines: {}", sent.len());
    assert!(sent.windows(2).all(|l| l[0].y < l[1].y && l[0].id != l[1].id), "each in its place, one under another");
    // a line's drawing: cut to it, the music's glyphs at the font's own size (4 spaces to the em), the text on it
    let (first, mm): (_, f64) = (&sent[0], head[6].parse().unwrap());
    assert!(!first.numbers("R").is_empty() && !first.numbers("K").is_empty() && first.numbers("T Leland").is_empty());
    let metro: Vec<char> = "qhe.".chars().flat_map(|c| score_core::glyphs::metro_text(&c.to_string()).chars().collect::<Vec<_>>()).collect();
    let mut heads = 0;
    for rec in first.records().iter().filter(|r| r[0] == "E" && r[1] == "Leland") {
        if common::draw::unhex(rec[rec.len() - 1]).chars().any(|c| metro.contains(&c)) { continue }
        assert!((rec[2].parse::<f64>().unwrap() - 4.0 * mm).abs() < 0.002, "{rec:?}");
        heads += 1;
    }
    assert!(heads > 16, "{heads}");
    assert!(first.records().iter().filter(|r| r[0] == "E" || r[0] == "T").all(|r| (0.0..200.0).contains(&r[5].parse::<f64>().unwrap())));
    let over = overlay(&s);
    assert!(over.starts_with("P 1\n") && over.contains("C 0.500 0.500 0.500 0.800\nR ") && over.contains("\nW\n"), "the edit cursor on its page, then the window's: {}", &over[..120]);
}

#[test]
fn a_line_is_sent_once() {
    let _one = alone();
    let s = Session::new(long());
    s.idle(3);
    let ids = |s: &Session| s.sent().iter().map(|l| l.id).collect::<Vec<_>>();
    let calls = |s: &Session| s.win(|w| (w.called("SetLine"), w.called("SetScene")));
    let (before, sent) = (ids(&s), calls(&s));
    s.idle(4);
    assert_eq!(calls(&s), sent, "nothing new, nothing sent");
    s.h.note_select(s.clips(0)[0], 1, true);
    s.idle(6);
    let now = ids(&s);
    assert_eq!(calls(&s).0, sent.0 + 1, "a note selected: its line again");
    assert!(now[0] != before[0] && now[1..] == before[1..] && s.win(|w| w.sent.last().copied()) == Some(now[0]));
    // (a line out of view: too, then nothing more)
    s.h.note_select(s.clips(0)[0], 94, true);
    s.idle(8);
    let last = ids(&s);
    assert_eq!(calls(&s).0, sent.0 + 2);
    assert!(last[last.len() - 1] != now[now.len() - 1] && last[..last.len() - 1] == now[..now.len() - 1]);
    let done = calls(&s);
    s.idle(6);
    assert_eq!(calls(&s), done);
}

#[test]
fn the_view_moves_itself() {
    let _one = alone();
    let s = Session::new(long());
    s.h.set_edit_cursor(6.2, false, false);
    s.idle(3);
    let cur = cursor_sent(&s);
    let to = |x: f64, y: f64, sp: f64| { s.win(|w| (w.view, w.moved) = ([x, y, sp], true)); s.idle(3) };
    to(40.0, 30.0, 9.0);
    assert_eq!((s.win(|w| w.view), cursor_sent(&s)), ([40.0, 30.0, 9.0], cur.clone()), "scrolled there: what's over the page stays put on it");
    to(40.0, 30.0, 11.0);
    assert_eq!((s.win(|w| w.view), space(&s)), ([40.0, 30.0, 11.0], 11.0), "zoomed there: taken on, not sent back, kept");
    assert_ne!(cursor_sent(&s), cur, "what's over it drawn again");
    // a middle drag over it: by the drag, no more
    s.mouse((500.0, 364.0), 64);
    s.mouse((420.0, 264.0), 64);
    s.up();
    s.idle(2);
    assert_eq!(s.win(|w| w.view), [120.0, 130.0, 11.0]);
}

#[test]
fn a_rubber_band_over_the_view() {
    let _one = alone();
    let s = Session::new(long());
    s.idle(3);
    let over = s.drag_with((700.0, 464.0), (820.0, 539.0), LMB, overlay);
    let (pages, window) = over.split_once("\nW\n").unwrap();
    assert!(window.contains("R 700.000 464.000 120.000 75.000"), "once, in the window's pixels: {window}");
    assert!(!pages.contains("120.000 75.000"));
}

#[test]
fn playback_followed_but_not_while_dragged() {
    let _one = alone();
    let s = Session::new(long());
    s.h.set_edit_cursor(2.0, false, false);
    s.win(|w| w.still = true);
    s.h.play();
    s.idle(4);
    s.win(|w| w.panning = true);
    let was = s.win(|w| w.view);
    s.win(|w| w.now += 40.0);
    s.idle(6);
    assert_eq!(s.win(|w| w.view), was, "the view held: left there");
    s.win(|w| w.panning = false);
    s.idle(6);
    assert_ne!(s.win(|w| w.view), was, "let go: the play position brought into view");
}

#[test]
fn the_view_s_always_on() {
    let _one = alone();
    // (the old setting that turned it off: read no more)
    let s = Session::new(long().setting("native", "0"));
    s.idle(3);
    assert!(s.win(|w| w.attached && w.called("Attach") >= 1 && w.rect[2] > 0));
    // its window gone: looked for again a second later, not every frame
    let was = s.win(|w| { w.can_attach = false; w.called("Attach") });
    s.idle(10);
    assert!(s.win(|w| w.called("Attach")) - was <= 6);
}

#[test]
fn selected_notes_are_coloured() {
    let _one = alone();
    let s = Session::new(orchestra());
    let ops = s.ops();
    let sel = colour("sel");
    assert_eq!(ops.iter().filter(|o| o.is_head() && o.coloured(sel)).count(), 3, "the violins' Gs");
    let light = colour("accent_200");
    assert!(!ops.iter().any(|o| (o.is(Kind::Rect) || o.is(Kind::Circle)) && !o.over && o.coloured(light)), "no box behind them");
}

#[test]
fn opened() {
    let _one = alone();
    // (a long view saved before, page = 0: not taken, the pages laid out by the core, drawn by the view)
    let s = Session::new(flute(12.0, &(1..=24).map(|i| n((i - 1) * Q, i * Q, 60 + ((i * 5) % 12) as i32)).collect::<Vec<_>>()).setting("page", "0"));
    s.idle(3);
    assert!(s.st()["page"] == true && !s.pages()["systems"].as_array().map_or(true, |l| l.is_empty()), "page mode");
    assert!(s.win(|w| w.attached && w.overlay.lines().count() > 0), "drawn by the view");
    s.tab_menu("view", 0);
    assert!(!s.win(|w| w.last_menu.contains("Page mode")), "no long view's switch");
    s.tab_menu("score", 0);
    assert!(s.win(|w| w.last_menu.contains("|Export")), "the export not greyed out: {}", s.win(|w| w.last_menu.clone()));
    let to = folder("opened").join("score");
    s.type_in(to.to_str().unwrap());
    s.tab_menu("score", "Export");
    s.act("export_go", json!({ "fmt": "svg" }));
    s.win(|w| w.input = None);
    let svg = std::fs::read_to_string(to.with_extension("svg")).unwrap_or_default();
    assert!(s.notice().unwrap_or_default().starts_with("Exported: ") && svg.matches('\u{e0a4}').count() >= 10, "the core's pages written as SVG: {:?} {}", s.notice(), svg.len());
}

#[test]
fn opened_where_the_view_can_t_be_put() {
    let _one = alone();
    let p = || flute(12.0, &(1..=24).map(|i| n((i - 1) * Q, i * Q, 60 + ((i * 5) % 12) as i32)).collect::<Vec<_>>());
    let s = Session::with(p(), |w, _| w.can_attach = false);
    // (laid out all the same, nothing sent to it; said in REAPER's console after a few seconds, once)
    let seconds = |s: &Session, n: usize| for _ in 0..n { s.win(|w| w.now += 0.5); s.idle(1) };
    seconds(&s, 4);
    assert!(s.win(|w| !w.attached && w.overlay.is_empty() && w.console.is_empty()) && !s.layout()["staves"].as_array().map_or(true, |l| l.is_empty()));
    seconds(&s, 16);
    assert_eq!(s.win(|w| w.console.matches("can't be shown").count()), 1, "{}", s.win(|w| w.console.clone()));
    drop(s);
    // (put there a second later: the score and the toolbar drawn in it, nothing said)
    let s = Session::with(p(), |w, _| w.can_attach = false);
    seconds(&s, 2);
    s.win(|w| w.can_attach = true);
    seconds(&s, 4);
    assert!(s.win(|w| w.attached && w.console.is_empty() && w.overlay.matches("\nT ").count() > 20), "{}", s.win(|w| w.console.clone()));
}

#[test]
fn exported_as_the_view_has_it() {
    let _one = alone();
    // (the pages drawn and written by the core, the score the window shows left as it was; cancelled: nothing written)
    let s = Session::new(flute(8.0, &(0..8).map(|i| n(i * 480, (i + 1) * 480, 72 + (i % 4) as i32)).collect::<Vec<_>>()).setting("page", "1"));
    s.idle(2);
    let (lay, pages) = (s.layout(), s.pages());
    let to = folder("exported").join("score");
    s.type_in(to.to_str().unwrap());
    s.tab_menu("score", "Export");
    s.act("export_go", json!({ "fmt": "svg" }));
    s.win(|w| w.input = None);
    let svg = std::fs::read_to_string(to.with_extension("svg")).unwrap_or_default();
    assert!(svg.matches("<rect").count() > 10 && svg.contains('\u{e0a4}'), "its staves and noteheads: {}", svg.len());
    assert!(s.layout() == lay && s.pages() == pages, "the score shown as it was");
    std::fs::remove_file(to.with_extension("svg")).unwrap();
    s.tab_menu("score", "Export");
    s.act("export_go", json!({ "fmt": "svg" }));
    assert!(!to.with_extension("svg").exists() && s.layout() == lay, "cancelled: nothing written");
}

// ---- what's shown over the score (above.rs) ----

fn say(s: &Session, op: Value) -> Value { let mut op = op; op["id"] = json!(s.id); call!(ScoreCore_EditorSay, op) }
/// the texts (Arial) drawn in the overlay's part: W, the window's; P, a page's
fn over_texts(s: &Session, part: &str) -> Vec<String> {
    let (mut out, mut at) = (vec![], "P".to_string());
    for line in overlay(s).lines() {
        let w: Vec<&str> = line.split(' ').collect();
        if w[0] == "P" || w[0] == "W" { at = w[0].into() } else if w[0] == "T" && w.get(1) == Some(&"Arial") && at == part { out.push(common::draw::unhex(w[w.len() - 1])) }
    }
    out
}
/// whether these texts are drawn, one over the other in this order
fn in_order(texts: &[String], wanted: &[&str]) -> bool {
    let at: Vec<Option<usize>> = wanted.iter().map(|w| texts.iter().position(|t| t.starts_with(w))).collect();
    at.iter().all(Option::is_some) && at.windows(2).all(|p| p[0] < p[1])
}
fn banner_buttons(s: &Session) -> Vec<Value> { list(&say(s, json!({ "op": "buttons" }))["buttons"]) }

#[test]
fn over_the_score_one_over_another() {
    let _one = alone();
    let s = Session::new(common::edit::scale().setting("page", "1"));
    s.idle(4);
    let w = s.win(|w| w.w);
    let raw = overlay(&s).rsplit("W\n").next().unwrap().to_string();
    let last = &raw[raw.rfind("\nK ").unwrap()..];
    let got = over_texts(&s, "W");
    assert!(raw.starts_with("K 0.000 94.000 80.000 ") && last.starts_with(&format!("\nK 0.000 0.000 {:.3} 94.000\n", w)) && last.ends_with("U\n")
            && ["Unhide all", "Score", "Layout"].iter().all(|t| got.iter().any(|g| g == t)), "the palette first, kept to its place, the toolbar last, kept to its own: {} {}", &raw[..80], &last[..60]);
    say(&s, json!({ "op": "notice", "text": "Noticed." }));
    s.idle(2);
    let got = over_texts(&s, "W");
    assert!(in_order(&got, &["Zoom: ", "Noticed.", "Unhide all"]) && !got.iter().any(|t| t == "OK")
            && banner_buttons(&s).iter().map(|b| str_of(&b["id"])).all(|id| id.starts_with("toast_")) && banner_buttons(&s).len() == 1,
            "a toast, no OK, over the zoom box: {got:?}");
    s.tab_menu("score", "Instrument setup");
    s.idle(2);
    s.win(|w| { w.input = Some("6".into()); w.by_hand = true });
    s.act("page_setup", json!({}));
    say(&s, json!({ "op": "say", "text": "Said." }));
    s.idle(2);
    let got = over_texts(&s, "W");
    assert!(in_order(&got, &["Zoom: ", "Instrument Setup", "Page setup", "Noticed.", "Said.", "Unhide all"]),
            "Instrument Setup over the zoom, the dialog over it, the toasts over it all: {got:?}");
    let b: Vec<Value> = banner_buttons(&s).into_iter().filter(|b| str_of(&b["id"]).starts_with("toast_")).collect();
    assert_eq!(b.len(), 2, "the toasts where they're drawn");
    let b = vec![b[1].clone()];
    s.dialog(json!({ "op": "close" }));
    s.win(|w| { w.input = None; w.by_hand = false });
    s.click((num(&b[0]["x"]) + num(&b[0]["w"]) / 2.0, num(&b[0]["y"]) + num(&b[0]["h"]) / 2.0));
    s.idle(2);
    let got = over_texts(&s, "W");
    assert!(banner_buttons(&s).len() == 1 && !got.iter().any(|t| t == "Said.") && got.iter().any(|t| t == "Noticed.") && got.iter().any(|t| t == "Instrument Setup"),
            "clicked: that toast gone, the other kept, Instrument Setup still open: {got:?}");
    s.keys(&[ESC]);
    s.idle(4);
    let n = s.win(|w| w.called("SetOverlay"));
    s.idle(4);
    assert_eq!(s.win(|w| w.called("SetOverlay")), n, "nothing new to draw: the overlay not sent again");
}

#[test]
fn over_no_score() {
    let _one = alone();
    let s = Session::new(project(vec![]));
    s.idle(4);
    let (w, h) = s.win(|w| (w.w, w.h));
    let raw = overlay(&s);
    assert!(raw.starts_with(&format!("W\nC 1.000 1.000 1.000 1.000\nR 0.000 0.000 {w:.3} {h:.3}")) && in_order(&over_texts(&s, "W"), &["No instrument tracks", "View", "Unhide all"])
            && !raw.contains("K 0.000 94.000"), "the message on the window's paper, the toolbar over it, no palette: {}", &raw[..90.min(raw.len())]);
}
