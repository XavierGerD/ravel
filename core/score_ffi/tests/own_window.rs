//! The editor's own window (ScoreView_Window, faked by the test host), driven by the editor (app.rs): opened as it was
//! (docked or floating, from the saved state), its size and scale taken on each frame, docked and floated, its close
//! the editor's end, which saves its state; everything drawn in it by the view; its mouse, its keys, its menus, the
//! dialogs and the clipboard; not made: said, the editor over.
use crate::common;
use common::*;

fn long() -> Project { flute(48.0, &(1..=96).map(|i| n((i - 1) * Q, i * Q, 60 + ((i * 5) % 12) as i32)).collect::<Vec<_>>()).setting("page", "1") }
const DOCKED: &str = "513 40 60 1100 420";
const FLOATING: &str = "512 40 60 1000 450";
fn open(p: Project) -> Session { let s = Session::new(p); s.idle(3); s }

#[test]
fn opened_as_it_was() {
    let _one = alone();
    let s = open(long().setting("window", DOCKED).size(900.0, 500.0));
    let o = s.win(|w| w.opened.clone());
    assert!(o["title"] == "Score Editor" && s.win(|w| w.calls.get("Window").is_some()), "titled Score Editor: {o}");
    assert_eq!([&o["dock"], &o["x"], &o["y"], &o["w"], &o["h"]], [513, 40, 60, 1100, 420].map(|v| json!(v)).each_ref(), "docked as saved, with the floating place and inside");
    assert!(s.win(|w| w.scene.starts_with("G ") && !w.sent.is_empty()), "the pages drawn by the view");
    assert_eq!(s.win(|w| w.rect), [80, 94, 820, 406], "the score's place: the window but the toolbar and the palette");
    let w = s.w.clone();
    let h = s.close();
    assert!(!w.borrow().open, "the editor's end closes the window");
    assert_eq!(h.setting_get("ScoreEditor", "window").as_deref(), Some(DOCKED), "its state saved as it ended");
    let s = Session::with(long().setting("window", DOCKED).size(900.0, 500.0), |w, _| w.scale = 1.5);
    s.idle(3);
    assert_eq!(s.win(|w| w.rect), [120, 141, 780, 359], "scale 1.5: the score's place takes it on");
}

#[test]
fn docked_and_floated() {
    let _one = alone();
    let s = open(long().setting("window", DOCKED));
    s.press("dock");
    s.idle(2);
    assert_eq!(s.win(|w| w.dock), 512, "Undock: the window told to float");
    let h = s.close();
    assert_eq!(h.setting_get("ScoreEditor", "window").as_deref(), Some("512 40 60 1100 420"), "saved so");
    let s = open(long().setting("window", FLOATING).size(1000.0, 450.0));
    assert_eq!(s.win(|w| w.opened["dock"].clone()), 512, "floating: opened floating");
    let r0 = s.win(|w| w.rect);
    s.win(|w| { (w.w, w.h) = (1200.0, 600.0); w.opened["w"] = json!(1200); w.opened["h"] = json!(600); w.opened["x"] = json!(80) });
    s.idle(2);
    let r1 = s.win(|w| w.rect);
    assert!(r1[..2] == r0[..2] && (r1[2] - r0[2], r1[3] - r0[3]) == (200, 150), "resized: the score's place follows it: {r0:?} {r1:?}");
    s.win(|w| w.open = false);
    assert!(!s.frame(), "closed by the user: the editor ends");
    assert_eq!(s.setting("window"), "512 80 60 1200 600", "its last state saved (floating, moved and resized)");
}

#[test]
fn not_made() {
    let _one = alone();
    let s = open(long());
    let w = s.w.clone();
    s.close();
    w.borrow_mut().can_open = false;
    w.borrow_mut().boxes.clear();
    assert!(!score_ffi::app::ScoreCore_Run(CMD, 0), "not opened");
    let boxes = w.borrow().boxes.clone();
    assert!(boxes.iter().any(|b| b.contains("its window couldn't be made")), "said: {boxes:?}");
}

/// the overlay's parts: W, the window's; P, a page's (its lines)
fn sections(overlay: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = vec![];
    for l in overlay.lines() {
        if l == "W" || l.starts_with("P ") { out.push((l.split(' ').next().unwrap().into(), vec![])) } else if let Some(s) = out.last_mut() { s.1.push(l.into()) }
    }
    out
}
fn window_part(s: &Session) -> Vec<String> { sections(&s.win(|w| w.overlay.clone())).into_iter().filter(|p| p.0 == "W").last().map(|p| p.1).unwrap_or_default() }
fn texts(lines: &[String]) -> Vec<String> {
    lines.iter().filter_map(|l| { let p: Vec<&str> = l.split(' ').collect(); (matches!(p[0], "T" | "E") && p.len() >= 8).then(|| common::draw::unhex(p[7])) }).collect()
}
fn ops<'a>(lines: &'a [String], tag: &str) -> Vec<Vec<&'a str>> { lines.iter().filter(|l| l.starts_with(&format!("{tag} "))).map(|l| l.split(' ').collect()).collect() }

#[test]
fn drawn_by_the_view() {
    let _one = alone();
    // (the View tab shown, where Dock is)
    let s = open(long().setting("window", FLOATING).setting("ribbon_tab", "view").size(900.0, 500.0));
    s.idle(9);
    let sec = sections(&s.win(|w| w.overlay.clone()));
    let w = window_part(&s);
    assert!(w.len() > 50 && sec.last().map(|p| p.0.as_str()) == Some("W"), "the window's drawing sent last, over what goes over the pages");
    assert!(ops(&w, "E").iter().filter(|o| o[1] == "Leland").count() >= 20, "the palette's glyphs in the music font");
    let between = |o: &Vec<&str>| { let v: Vec<f64> = o[1..5].iter().map(|v| v.parse().unwrap()).collect(); (v[0] == v[2] && v[0].rem_euclid(1.0) != 0.5) || (v[1] == v[3] && v[1].rem_euclid(1.0) != 0.5) };
    let off: Vec<_> = ops(&w, "L").into_iter().filter(between).collect();
    assert!(off.is_empty() && ops(&w, "R").len() > 20, "lines up or across on whole pixels or through their centres: {off:?}");
    let (attach, overlay) = s.win(|w| (w.calls.get("Attach").copied().unwrap_or(0), w.calls.get("SetOverlay").copied().unwrap_or(0)));
    assert!(attach >= 12 && (1..=3).contains(&overlay), "the view attached each frame, the drawing sent when it changes: {attach} {overlay}");
    let t = texts(&w);
    assert!(t.iter().any(|t| t == "Dock") && !t.iter().any(|t| t == "Undock"), "floating: its button says Dock");
    let s = open(long().setting("window", DOCKED).setting("ribbon_tab", "view").size(900.0, 500.0));
    let t = texts(&window_part(&s));
    assert!(["View", "Score", "Layout", "Filter", "Undock"].iter().all(|x| t.iter().any(|t| t == x)), "docked: Undock; the ribbon's tabs: {t:?}");
    let s = open(project(vec![]).setting("page", "1").setting("window", FLOATING).size(900.0, 500.0));
    assert!(s.win(|w| w.scene.is_empty() && w.rect == [0, 0, 0, 0]), "no score: no pages sent, the score given no place");
}

fn two() -> Project {
    let line = |p: i32| (0..16i64).map(|b| n(b * Q, (b + 1) * Q, p + (b % 5) as i32)).collect::<Vec<_>>();
    project(vec![track("Flute", vec![item(0.0, 8.0, &line(72))]), track("Cello", vec![item(0.0, 8.0, &line(48))])])
        .setting("page", "1").setting("window", FLOATING).size(1100.0, 560.0)
}
/// note k (from 1) of staff si (from 1), in the window
fn note_at(s: &Session, si: i64, k: usize) -> P { s.hit_center(&s.find(json!({ "staff": si, "ids": true }))[k - 1]) }
/// between notes k and k + 1 of staff si, a space under its top line
fn between(s: &Session, si: i64, k: usize) -> P {
    let h = s.find(json!({ "staff": si, "ids": true }));
    let mid = |m: &Value| (num(&m["x1"]) + num(&m["x2"])) / 2.0;
    let top = num(&s.layout()["staves"][si as usize - 1]["top"]);
    s.placed().screen((mid(&h[k - 1]) + mid(&h[k])) / 2.0, top + 1.0)
}
/// the editor as it is: notes selected, bars, last pitch, zoom, scroll
fn state(s: &Session) -> String {
    s.idle(1);
    let st = s.st();
    let bars = if st["sel_bars"].is_object() { format!("{}-{}", st["sel_bars"]["a"]["bar"], st["sel_bars"]["b"]["bar"]) } else { "-".into() };
    format!("sel {} bars {bars} pitch {} sp {:.4} x {:.4} y {:.4} input {}", (0..2).map(|t| s.notes_of(t).iter().filter(|n| n.sel).count()).sum::<usize>(), st["last_pitch"], num(&st["sp"]), num(&st["scroll_x"]), num(&st["scroll_y"]), st["input"])
}

#[test]
fn the_mouse() {
    let _one = alone();
    let s = open(two());
    let mut trace = vec![];
    let mut mark = |s: &Session, what: &str| trace.push(format!("{what}: {}", state(s)));
    s.click(note_at(&s, 1, 2));
    mark(&s, "click");
    s.click_with(note_at(&s, 1, 4), LMB | SHIFT);
    mark(&s, "shift click");
    s.click_with(note_at(&s, 2, 3), LMB | CTRL);
    mark(&s, "ctrl click");
    let a = note_at(&s, 1, 3);
    s.drag(a, (a.0, a.1 - 14.0));
    mark(&s, "note dragged");
    let (a, b) = (between(&s, 2, 1), between(&s, 1, 3));
    s.drag((a.0, a.1 + 30.0), (b.0, b.1 - 30.0));
    mark(&s, "band");
    s.click(between(&s, 1, 4));
    mark(&s, "bar");
    s.click_with(between(&s, 2, 5), LMB | SHIFT);
    mark(&s, "passage");
    s.click((20.0, 200.0));
    mark(&s, "gutter");
    for (w, cap, hw) in [(120.0, 0, 0.0), (-240.0, SHIFT, 0.0), (120.0, CTRL, 0.0), (0.0, 0, 120.0)] {
        s.win(|x| { (x.mx, x.my, x.cap, x.wheel, x.hwheel) = (400.0, 224.0, cap, w, hw) });
        s.frame();
        s.win(|x| x.cap = 0);
        s.frame();
    }
    mark(&s, "wheel");
    s.drag_with((500.0, 150.0), (440.0, 130.0), 64, |_| ());
    s.drag_with((500.0, 150.0), (520.0, 170.0), LMB | 16, |_| ());
    mark(&s, "pans");
    s.menu(note_at(&s, 1, 5), "Articulation>Staccato");
    mark(&s, "note menu");
    s.tab_menu("view", "Radial note menu on right-click");
    s.mouse(note_at(&s, 2, 4), RMB);
    s.idle(1);
    let m = call!(ScoreCore_EditorRadial, json!({ "id": s.id, "op": "menu" }));
    let at = |r: f64, a: &Value| (num(&m["x"]) + r * num(a).cos(), num(&m["y"]) + r * num(a).sin());
    let g = list(&m["pages"][0]).into_iter().find(|g| g["id"] == "Dynamic").unwrap();
    let pp = list(&g["children"]).into_iter().find(|c| c["id"] == "pp").unwrap();
    s.mouse((num(&m["x"]), num(&m["y"])), RMB);
    for p in [at((num(&m["inner"]) + num(&m["middle"])) / 2.0, &g["angle"]), at((num(&m["middle"]) + num(&m["outer"])) / 2.0, &pp["angle"])] { s.mouse(p, RMB); s.mouse(p, RMB) }
    s.up();
    mark(&s, "radial");
    let want = ["click: sel 1 bars - pitch 73.0 sp 9.0000 x 38.0000 y 0.0000",
                "shift click: sel 3 bars - pitch 75.0 sp 9.0000 x 38.0000 y 0.0000",
                "ctrl click: sel 4 bars - pitch 50.0 sp 9.0000 x 38.0000 y 0.0000",
                "note dragged: sel 4 bars - pitch 79.0 sp 9.0000 x 38.0000 y 0.0000",
                "band: sel 4 bars - pitch 79.0 sp 9.0000 x 38.0000 y 0.0000",
                "bar: sel 4 bars 0-0 pitch 79.0 sp 9.0000 x 38.0000 y 0.0000",
                "passage: sel 16 bars 0-1 pitch 79.0 sp 9.0000 x 38.0000 y 0.0000",
                "gutter: sel 16 bars 0-1 pitch 79.0 sp 9.0000 x 38.0000 y 0.0000",
                "wheel: sel 16 bars 0-1 pitch 79.0 sp 9.9000 x 208.0000 y 11.0000",
                "pans: sel 16 bars 0-1 pitch 79.0 sp 9.9000 x 248.0000 y 11.0000",
                "note menu: sel 16 bars 0-1 pitch 79.0 sp 9.9000 x 208.0000 y 11.0000",
                "radial: sel 16 bars 0-1 pitch 79.0 sp 9.9000 x 208.0000 y 11.0000"];
    let got: Vec<String> = trace.iter().map(|t| t.replace(" input false", "")).collect();
    assert_eq!(got, want, "as it did with the editor's script (recorded 2026-12-23)");
    assert_eq!(s.undo(), ["move notes", "note value", "staccato", "dynamic pp"]);
}

#[test]
fn ctrl_wheel_from_a_centred_page() {
    let _one = alone();
    let line = |p: i32| (0..64i64).map(|b| n(b * Q, (b + 1) * Q, p + (b % 5) as i32)).collect::<Vec<_>>();
    let s = open(project(vec![track("Flute", vec![item(0.0, 32.0, &line(72))]), track("Cello", vec![item(0.0, 32.0, &line(48))])])
        .setting("page", "1").setting("window", FLOATING).setting("staff_mm", "4").setting("space", "9.5589245313108").size(2354.0, 1377.0));
    let hs = s.find(json!({ "staff": 1, "ids": true }));
    let (w, h) = s.win(|w| (w.w, w.h));
    let k = (0..hs.len()).filter(|&k| { let p = s.hit_center(&hs[k]); p.1 > 0.0 && p.1 < h }).min_by(|&a, &b| {
        let d = |k: usize| (s.hit_center(&hs[k]).0 - w * 0.6).abs();
        d(a).total_cmp(&d(b))
    }).unwrap() + 1;
    let (x, y) = note_at(&s, 1, k);
    let (left0, sp0) = (s.placed().system_rect(&s.placed().pages["systems"][0]).4, s.space());
    let zoom = |s: &Session, at: P, by: f64| { s.win(|w| { (w.mx, w.my, w.cap, w.wheel) = (at.0, at.1, CTRL, by) }); s.frame(); s.win(|w| w.cap = 0); s.idle(2) };
    zoom(&s, (x, y), 240.0);
    let (x2, y2) = note_at(&s, 1, k);
    assert!(s.space() > sp0 * 1.15 && left0 > 100.0 && (x2 - x).abs() <= 1.0 && (y2 - y).abs() <= 1.0,
            "zoomed in till wider than the view: the note kept under the mouse: {left0} {sp0} {} {:?} {:?}", s.space(), (x, y), (x2, y2));
    zoom(&s, (x2, y2), -480.0);
    let left = s.placed().system_rect(&s.placed().pages["systems"][0]).4;
    assert!(num(&s.st()["scroll_x"]) == 0.0 && left > 100.0, "zoomed out till it fits: centred again: {left}");
}

const KEY_UP: i64 = 30064;
const KEY_RIGHT: i64 = 1919379572;
const KEY_DELETE: i64 = 6579564;

#[test]
fn the_keys() {
    let _one = alone();
    let s = open(two());
    let mut trace = vec![];
    let mut mark = |s: &Session, what: &str| trace.push(format!("{what}: {}", state(s)));
    s.click(note_at(&s, 1, 2));
    s.keys(&[KEY_UP]);
    mark(&s, "up a step");
    s.keys_with(&[26], CTRL);
    mark(&s, "Ctrl+Z");
    s.keys_with(&[25], CTRL);
    mark(&s, "Ctrl+Y");
    s.keys_with(&[KEY_UP], SHIFT);
    s.keys_with(&[KEY_UP], CTRL);
    mark(&s, "Shift+Up, Ctrl+Up");
    s.keys(&[KEY_RIGHT]);
    mark(&s, "Right");
    s.keys(&[46]);
    mark(&s, "a dot");
    s.click(note_at(&s, 2, 3));
    s.keys(&[KEY_DELETE]);
    mark(&s, "Delete");
    s.keys_with(&[26], CTRL);
    s.keys(&[110, 99, 100, 101, ESC]);
    mark(&s, "note input: c d e, Esc");
    s.keys(&[43, 45, 45]);
    mark(&s, "zoom");
    // (as with the editor's script, recorded 2026-12-23, but for the host's undo: it puts the notes back as the step
    // before left them, none selected, where the fake REAPER kept the selection: note input then on the flute's staff)
    let want = ["up a step: sel 1 bars - pitch 73.0 sp 9.0000 x 38.0000 y 0.0000",
                "Ctrl+Z: sel 0 bars - pitch 73.0 sp 9.0000 x 38.0000 y 0.0000",
                "Ctrl+Y: sel 1 bars - pitch 73.0 sp 9.0000 x 38.0000 y 0.0000",
                "Shift+Up, Ctrl+Up: sel 1 bars - pitch 73.0 sp 9.0000 x 38.0000 y 0.0000",
                "Right: sel 1 bars - pitch 73.0 sp 9.0000 x 38.0000 y 0.0000",
                "a dot: sel 1 bars - pitch 73.0 sp 9.0000 x 38.0000 y 0.0000",
                "Delete: sel 0 bars - pitch 50.0 sp 9.0000 x 38.0000 y 0.0000",
                "note input: c d e, Esc: sel 1 bars - pitch 75.0 sp 9.0000 x 38.0000 y 0.0000",
                "zoom: sel 1 bars - pitch 75.0 sp 7.8261 x 0.0000 y 0.0000"];
    let got: Vec<String> = trace.iter().map(|t| t.replace(" input false", "")).collect();
    assert_eq!(got, want);
    assert_eq!(s.undo(), ["move notes", "transpose", "transpose", "note value", "insert note", "insert note", "insert note"], "the delete undone: not kept");
    // Ctrl+Alt+2 as the window gives it (the digit, Ctrl and Alt held): voice 2, again on another note; Alt+4: an eighth
    let n0 = s.undo().len();
    s.click(note_at(&s, 1, 6));
    s.keys_with(&[50], CTRL | ALT);
    s.click(note_at(&s, 1, 8));
    s.keys_with(&[50], CTRL | ALT);
    assert_eq!(s.undo()[n0..], ["voice 2", "voice 2"], "each press its own");
    s.keys_with(&[52], ALT);
    assert_eq!(s.undo().len(), n0 + 3, "Alt+4: the note's value: {:?}", &s.undo()[n0..]);
    // a dialog's field: Ctrl or Alt with a digit not typed, AltGr's @ (Ctrl+Alt), a euro sign, a 7
    s.win(|w| { w.by_hand = true; w.input = None });
    s.act("go_to_bar", json!({}));
    s.keys_with(&[55], ALT);
    s.keys_with(&[50], CTRL | ALT);
    s.keys_with(&[64], CTRL | ALT);
    s.keys(&[0x7500_0000 + 0x20AC, 55]);
    assert_eq!(s.st()["dialog"]["fields"][0]["text"], "@€7");
    s.keys(&[ESC]);
}

#[test]
fn a_note_s_menu_at_the_mouse() {
    let _one = alone();
    let s = open(two());
    let p = note_at(&s, 1, 5);
    s.win(|w| w.menu_log.clear());
    s.menu(p, "Articulation>Staccato");
    let log = s.win(|w| w.menu_log.clone());
    assert!(log.len() == 1 && (log[0].1 as f64 - p.0).abs() <= 1.0 && (log[0].2 as f64 - p.1).abs() <= 1.0 && s.undo() == ["staccato"], "{log:?} {p:?}");
}

#[test]
fn a_dialog_in_it_and_the_clipboard() {
    let _one = alone();
    let s = open(two());
    s.win(|w| { w.by_hand = true; w.input = None; w.clipboard.clear() });
    s.tab_menu("score", "Title, subtitle, composer, lyricist...");
    s.keys(&[97, 98, 99]);
    s.keys_with(&[1, 3], CTRL);
    let clip = s.win(|w| w.clipboard.clone());
    s.keys(&[9]);
    s.keys_with(&[22], CTRL);
    s.keys(&[ENTER]);
    assert!(clip == "abc" && s.st()["dialog"].is_null(), "typed, copied: {clip:?}");
    assert_eq!((s.data("credit_title"), s.data("credit_subtitle")), ("abc".into(), "abc".into()), "pasted into the next field, Enter: its values");
    s.act("go_to_bar", json!({}));
    s.keys(&[50]);
    let ok = list(&s.st()["dialog"]["hits"]).into_iter().find(|h| h["id"] == "ok").expect("its OK");
    s.click((num(&ok["x"]) + num(&ok["w"]) / 2.0, num(&ok["y"]) + num(&ok["h"]) / 2.0));
    assert!(s.st()["dialog"].is_null(), "its OK clicked");
}
