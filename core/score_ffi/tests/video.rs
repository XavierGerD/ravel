//! Video export's timeline (score_core/src/video.rs) for a score laid out on its pages, by the project's tempo:
//! a segment a line, in order, timed as the project plays them, the cursor's knots where the notes are.
use crate::common;

use common::*;
use serde_json::Value;

fn timeline(s: &Session) -> Value { s.front(); call!(ScoreCore_VideoTimeline) }

#[test]
fn a_line_at_a_time() {
    let _one = alone();
    // (twelve bars of quarters at 90 a quarter: two thirds of a second each, 32 seconds in all)
    let notes: Vec<N> = (0..48).map(|i| n(i * Q, (i + 1) * Q, 60 + (i % 12) as i32)).collect();
    let s = Session::new(flute(32.0, &notes).markers(&[mk(0.0, 90.0, 4, 4)]).setting("page", "1"));
    s.idle(3);
    let (tl, pages) = (timeline(&s), s.pages());
    let (segs, systems) = (list(&tl["segments"]), list(&pages["systems"]));
    assert!(segs.len() >= 2 && segs.len() == systems.len(), "a segment a line: {} {}", segs.len(), systems.len());
    let bar = 4.0 * 2.0 / 3.0;
    assert!(num(&tl["start"]).abs() < 1e-6 && (num(&tl["end"]) - (32.0 + 2.0)).abs() < 1e-6, "from bar 1 to the last bar's end, and the tail: {}", tl["end"]);
    // (the paper: A4's, its margins 12 mm)
    let (space, margin) = (num(&pages["space"]), 12.0);
    assert_eq!((num(&tl["paper"]["w"]), num(&tl["paper"]["h"])), (210.0, 297.0));
    assert_eq!(tl["pages"], pages["count"], "its pages: where its lines' own drawings start");
    let mut t = 0.0;
    for (sg, sy) in segs.iter().zip(&systems) {
        assert_eq!(sg["page"], sy["page"]);
        let t0 = (num(&sy["m1"]) - 1.0) * bar;
        assert!((num(&sg["t0"]) - t0).abs() < 1e-6 && (num(&sg["t0"]) - t).abs() < 1e-6, "each line from where the last ended, at its first bar's time");
        assert!((num(&sg["t1"]) - num(&sy["m2"]) * bar).abs() < 1e-6, "to its last bar's end");
        t = num(&sg["t1"]);
        // (its box: 5 spaces over the line's top, room for what's above it, whatever is over it: the line's drawn alone)
        let (top, ly) = (margin + num(&sy["y"]) * space, num(&sg["line"]["y"]));
        assert!((ly - (top - 5.0 * space)).abs() < 1e-6, "its box where the page puts the line: {ly} {top}");
        let right = num(&sg["line"]["x"]) + num(&sg["line"]["w"]);
        let knots: Vec<(f64, f64)> = list(&sg["knots"]).iter().map(|k| (num(&k[0]), num(&k[1]))).collect();
        let bars = num(&sy["m2"]) - num(&sy["m1"]) + 1.0;
        assert_eq!(knots.len() as f64, bars * 4.0 + 1.0, "a knot a note, and the line's end");
        assert!(knots.windows(2).all(|w| w[1].0 > w[0].0 && w[1].1 > w[0].1), "forward in time and across: {knots:?}");
        assert!(knots.iter().all(|k| k.1 > margin && k.1 <= 210.0 - margin + 1e-6), "on the page, within its margins (a full line: its end on the margin): {knots:?} {sy}");
        assert!(num(&sg["y1"]) < num(&sg["y2"]) && num(&sg["y1"]) > ly && num(&sg["y2"]) < ly + num(&sg["line"]["h"]), "the cursor within the box");
        assert!(right >= knots[knots.len() - 1].1 && right <= 210.0 - margin + 1e-6, "to the line's end: {right}");
    }
    assert!((t - 32.0).abs() < 1e-6);
}

/// the cursor's knots where the exported pages draw the notes: a black notehead at each onset's x (the drawing
/// list's points, the knots' mm)
#[test]
fn where_the_page_draws_the_notes() {
    let _one = alone();
    let notes: Vec<N> = (0..48).map(|i| n(i * Q, (i + 1) * Q, 60 + (i % 12) as i32)).collect();
    let s = Session::with(flute(32.0, &notes).markers(&[mk(0.0, 90.0, 4, 4)]).setting("page", "1"), |w, _| w.exports = Some(vec![]));
    s.idle(3);
    let to = folder("video-notes").join("score");
    s.type_in(to.to_str().unwrap());
    s.tab_menu("score", "Export");
    s.act("export_go", serde_json::json!({ "fmt": "pdf" }));
    let drawn = s.win(|w| w.exports.clone().unwrap())[0].list.clone();
    // ("T Leland size 0 0 x y glyph": U+E0A4, a black notehead, as UTF-8 in hex)
    let heads: Vec<f64> = drawn.lines().filter(|l| l.starts_with("T Leland ") && l.ends_with(" ee82a4"))
        .filter_map(|l| l.split(' ').nth(5)?.parse().ok()).collect();
    assert!(heads.len() >= 16, "{}", heads.len());
    let tl = timeline(&s);
    let mut checked = 0;
    for sg in list(&tl["segments"]).iter().filter(|sg| sg["page"] == 1) {
        let knots = list(&sg["knots"]);
        for k in &knots[..knots.len() - 1] {
            let pt = num(&k[1]) * 72.0 / 25.4;
            assert!(heads.iter().any(|h| (h - pt).abs() < 0.01), "a notehead at {pt} pt: {heads:?}");
            checked += 1;
        }
    }
    assert!(checked >= 16, "{checked}");
}

/// a drawing list's drawings, each its lines after its "P w h"
fn drawings(list: &str) -> Vec<Vec<&str>> {
    let mut out: Vec<Vec<&str>> = vec![];
    for l in list.lines() { if l.starts_with("P ") { out.push(vec![]) } else if let Some(d) = out.last_mut() { d.push(l) } }
    out
}

/// a video following the lines draws each one alone: its drawing list has the pages, then each line on its own (the
/// pages' music shared out among them, a line's own notes and none of the lines above and below it), and its shots
/// show those, the whole picture white around them
#[test]
fn each_line_drawn_alone() {
    use serde_json::json;
    let _one = alone();
    let notes: Vec<N> = (0..48).map(|i| n(i * Q, (i + 1) * Q, 60 + (i % 12) as i32)).collect();
    let s = Session::with(flute(32.0, &notes).markers(&[mk(0.0, 90.0, 4, 4)]).setting("page", "1"), |w, h| {
        w.exports = Some(vec![]);
        w.videos = Some(vec![]);
        h.keep_renders();
    });
    s.idle(3);
    let dir = folder("video-lines");
    s.type_in(dir.join("lines").to_str().unwrap());
    s.act("export", json!({ "pdf": true, "video": true, "dir": dir.to_str().unwrap() }));
    s.act("export_go", json!({ "fmt": "video", "subset": "score", "follow": "system", "cursor": false }));
    for _ in 0..20 { if !s.win(|w| w.videos.clone().unwrap()).is_empty() { break } s.idle(1) }
    let v = s.win(|w| w.videos.clone().unwrap()).remove(0);
    let pages = s.pages();
    let (count, systems) = (num(&pages["count"]) as usize, list(&pages["systems"]));
    let d = drawings(&v.list);
    assert!(systems.len() >= 2 && d.len() == count + systems.len(), "{count} pages and {} lines: {} drawings", systems.len(), d.len());
    // ("T Leland ..." the music; " ee82a4" a black notehead, its glyph as UTF-8 in hex)
    let music = |d: &[Vec<&str>]| { let mut m: Vec<String> = d.iter().flatten().filter(|l| l.starts_with("T Leland ")).map(|l| l.to_string()).collect(); m.sort(); m };
    assert_eq!(music(&d[..count]), music(&d[count..]), "the pages' music, each of it in one line's drawing");
    for (k, sy) in systems.iter().enumerate() {
        let heads = d[count + k].iter().filter(|l| l.starts_with("T Leland ") && l.ends_with(" ee82a4")).count();
        assert_eq!(heads as f64, (num(&sy["m2"]) - num(&sy["m1"]) + 1.0) * 4.0, "line {}: its own quarters alone", k + 1);
    }
    // ("S page scale dx dy clipx clipy clipw cliph r g b")
    let shots: Vec<Vec<f64>> = v.film.lines().filter(|l| l.starts_with("S ")).map(|l| l.split(' ').skip(1).filter_map(|t| t.parse().ok()).collect()).collect();
    let shown: Vec<usize> = shots.iter().map(|s| s[0] as usize).collect();
    assert_eq!(shown, (count + 1..=count + systems.len()).collect::<Vec<_>>(), "a shot a line, each its own drawing");
    assert!(shots.iter().all(|s| s[4..] == [0.0, 0.0, 3840.0, 2160.0, 1.0, 1.0, 1.0]), "on white, the whole picture: {shots:?}");
}

/// the banner's buttons as drawn last (above.rs's)
fn buttons(s: &Session) -> Vec<Value> { s.idle(1); list(&call!(ScoreCore_EditorSay, serde_json::json!({ "id": s.id, "op": "buttons" }))["buttons"]) }

/// Video in the Export panel (in REAPER with macOS's extension): each video's sound rendered by REAPER (a part's: its
/// tracks alone), its frames handed to the encoder, how far it is in a banner, the user told; Cancel in the banner stops
/// it, nothing left of the one stopped
#[test]
fn a_video_exported() {
    use serde_json::json;
    let _one = alone();
    let dir = folder("video-export");
    let to = |f: &str| dir.join(f).to_str().unwrap().to_string();
    let s = Session::with(orchestra().markers(&[mk(0.0, 120.0, 4, 4)]).data("credit_title", "Trio"), |w, h| {
        w.exports = Some(vec![]);
        w.videos = Some(vec![]);
        h.keep_renders();
    });
    s.idle(3);
    let export = |facts: serde_json::Value, path: &str| {
        s.type_in(path);
        s.act("export", json!({ "pdf": true, "video": true, "dir": dir.to_str().unwrap() }));
        let mut go = facts;
        go["fmt"] = json!("video");
        s.act("export_go", go);
        s.idle(1);
    };

    // (the full score: the whole mix, its page at a time)
    // (25%, then 50% till the steps are cleared)
    s.win(|w| w.video_steps = std::iter::once(0.25).chain([0.5; 100]).collect());
    export(json!({ "subset": "score", "follow": "page", "cursor": true }), &to("full"));
    assert_eq!(s.win(|w| w.last_input.clone()).unwrap().title, "Export the full score as a video");
    // (the modal: its title | its text)
    let banner = || { let v = s.st()["video"].clone(); v.is_object().then(|| format!("{} | {}", v["title"].as_str().unwrap(), v["text"].as_str().unwrap())) };
    // (frames run till it's so, at most 20: the banner after each)
    let until = |done: &dyn Fn() -> bool| {
        let mut seen = vec![];
        for _ in 0..20 { if done() { return seen } s.idle(1); seen.push(banner().unwrap_or_default()) }
        panic!("not so after 20 frames: {seen:?}")
    };
    assert_eq!(banner().as_deref(), Some("Exporting the video | Getting the pages ready..."), "said at once, before its pages are laid out");
    assert!(s.h.renders().is_empty() && s.win(|w| w.videos.clone().unwrap()).is_empty() && std::fs::read_dir(&dir).unwrap().next().is_none(), "nothing done yet");
    let seen = until(&|| !s.h.renders().is_empty());
    let sound = "Exporting the video | Rendering the sound of the score...";
    assert!(seen.iter().filter(|b| b.as_str() == sound).count() >= 3, "said, and painted, before REAPER's render holds everything up: {seen:?}");
    let r = s.h.renders();
    assert_eq!((r.len(), r[0].solo.clone(), r[0].start), (1, None, 0.0), "the mix, from the start: {r:?}");
    assert!(r[0].end > 0.0);
    let v = s.win(|w| w.videos.clone().unwrap());
    assert_eq!((v.len(), v[0].out.clone(), v[0].wav.clone()), (1, to("full.mp4"), r[0].path.clone()));
    let cursor = |film: &str| film.lines().filter(|l| l.starts_with("F ")).any(|l| l.split(' ').count() == 5);
    assert!(v[0].list.starts_with("P ") && v[0].film.starts_with("V 3840 2160 30 ") && cursor(&v[0].film), "its pages, its frames: {}", &v[0].film[..60]);
    assert_eq!(banner().as_deref(), Some("Exporting the video | Drawing the frames of the score: 0%"));
    s.idle(1);
    assert_eq!(banner().as_deref(), Some("Exporting the video | Drawing the frames of the score: 25%"));
    assert_eq!(s.st()["video"]["done"], json!(0.25), "its bar a quarter full");
    assert!(buttons(&s).iter().any(|b| b["id"] == "video_cancel"), "with Cancel");
    let drawn: Vec<String> = s.texts().into_iter().map(|o| o.s).collect();
    assert!(["Exporting the video", "Drawing the frames of the score: 50%", "Cancel"].iter().all(|t| drawn.iter().any(|d| d == t)), "the modal drawn: {drawn:?}");
    // (nothing under it: no click, key or wheel does anything; the native view locked, scrolling and zooming nothing)
    assert_eq!(s.win(|w| w.locked), Some(true));
    let (project, at) = (s.h.state(), (s.st()["scroll_x"].clone(), s.st()["scroll_y"].clone()));
    let head = s.heads()[3];
    s.click(head);
    s.keys(&[127, 8]);
    s.typed("a1");
    s.win(|w| w.wheel = -360.0);
    s.idle(1);
    assert_eq!((s.h.state() == project, (s.st()["scroll_x"].clone(), s.st()["scroll_y"].clone())), (true, at), "the score as it was");
    assert!(s.st()["dialog"].is_null() && s.st()["export"].is_null(), "nothing opened");
    s.win(|w| w.video_steps.clear());
    until(&|| banner().is_none());
    assert_eq!(s.win(|w| w.locked), Some(false), "unlocked once it's done");
    assert_eq!((banner(), s.notice()), (None, Some(format!("Exported: {}", to("full.mp4")))), "done: the banner let go");
    assert!(std::fs::metadata(to("full.mp4")).is_ok());
    assert!(std::fs::read_dir(&dir).unwrap().all(|e| e.unwrap().file_name().to_str().unwrap().ends_with(".mp4")), "the lists, films and sound let go");

    // (every part: each one's tracks alone, a line at a time, no cursor; stopped by Cancel in the second)
    // (Violins I: 10% then done; Violas: its sound, its frames begun, 10%, and on till it's cancelled)
    s.win(|w| w.video_steps = [0.1, 2.0, 0.1, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9].into());
    export(json!({ "subset": "parts", "follow": "system", "cursor": false }), &to("parts"));
    assert_eq!(banner().as_deref(), Some("Exporting 4 videos | Getting the pages ready..."));
    until(&|| s.win(|w| w.videos.clone().unwrap()).len() == 3);
    s.idle(1);
    let r = s.h.renders();
    assert_eq!(r[1].solo, Some(vec![1]), "the first part's track (under the Strings folder): {r:?}");
    assert_eq!(s.win(|w| w.videos.clone().unwrap()).len(), 3, "the score's, then two parts'");
    assert_eq!(banner().as_deref(), Some("Exporting videos (2 of 4) | Drawing the frames of Violas: 10%"));
    let film = s.win(|w| w.videos.clone().unwrap())[2].film.clone();
    // (a line filling the picture: bigger than a page as tall as it, 2160 px for A4's 297 mm)
    let scales: Vec<f64> = film.lines().filter(|l| l.starts_with("S ")).filter_map(|l| l.split(' ').nth(2)?.parse().ok()).collect();
    assert!(!cursor(&film) && !scales.is_empty() && scales.iter().all(|&k| k > 2.0 * 2160.0 / 297.0), "a line at a time, no cursor: {scales:?} {}", &film[..80]);
    let b = buttons(&s).into_iter().find(|b| b["id"] == "video_cancel").unwrap();
    s.click((num(&b["x"]) + num(&b["w"]) / 2.0, num(&b["y"]) + num(&b["h"]) / 2.0));
    s.idle(3);
    assert_eq!(banner(), None);
    assert_eq!(s.notice(), Some(format!("Video export cancelled.\nExported: {}", to("parts - Violins I.mp4"))), "what was written before");
    assert_eq!(s.h.renders().len(), 3, "the parts after it not begun");
    let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    assert_eq!(left, ["full.mp4", "parts - Violins I.mp4"]);

    // (cancelled while its pages are got ready: nothing laid out, nothing rendered)
    export(json!({ "subset": "all", "follow": "page", "cursor": true }), &to("all"));
    assert_eq!(banner().as_deref(), Some("Exporting 5 videos | Getting the pages ready..."));
    let b = buttons(&s).into_iter().find(|b| b["id"] == "video_cancel").unwrap();
    s.click((num(&b["x"]) + num(&b["w"]) / 2.0, num(&b["y"]) + num(&b["h"]) / 2.0));
    s.idle(PAINT_FRAMES);
    assert_eq!((banner(), s.notice().as_deref()), (None, Some("Video export cancelled.")));
    assert_eq!(s.h.renders().len(), 3, "nothing more rendered");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "nothing more written");
}

/// a video following the lines shows the score's title, subtitle and composer with its first line, as page 1 has
/// them over it: in that line's drawing alone, its box from the page's margin and across it to take them in; the lines
/// after it as before
#[test]
fn the_title_with_the_first_line() {
    use serde_json::json;
    let _one = alone();
    let notes: Vec<N> = (0..48).map(|i| n(i * Q, (i + 1) * Q, 60 + (i % 12) as i32)).collect();
    let score = flute(32.0, &notes).markers(&[mk(0.0, 90.0, 4, 4)]).setting("page", "1")
        .data("credit_title", "Trio").data("credit_subtitle", "for flute").data("credit_composer", "Anon.");
    let s = Session::with(score, |w, h| {
        w.exports = Some(vec![]);
        w.videos = Some(vec![]);
        h.keep_renders();
    });
    s.idle(3);
    let dir = folder("video-title");
    s.type_in(dir.join("titled").to_str().unwrap());
    s.act("export", json!({ "pdf": true, "video": true, "dir": dir.to_str().unwrap() }));
    s.act("export_go", json!({ "fmt": "video", "subset": "score", "follow": "system", "cursor": false }));
    for _ in 0..20 { if !s.win(|w| w.videos.clone().unwrap()).is_empty() { break } s.idle(1) }
    let v = s.win(|w| w.videos.clone().unwrap()).remove(0);
    let (pages, tl) = (s.pages(), timeline(&s));
    let (count, systems) = (num(&pages["count"]) as usize, list(&pages["systems"]));
    let d = drawings(&v.list);
    assert!(systems.len() >= 2 && d.len() == count + systems.len(), "{count} pages and {} lines: {} drawings", systems.len(), d.len());
    // ("T Edwin ..." a credit or another text, its text as UTF-8 in hex: "Trio", "for flute", "Anon.")
    let credits = |d: &[&str]| { let mut c: Vec<String> = d.iter().filter(|l| l.starts_with("T Edwin ") && ["5472696f", "666f7220666c757465", "416e6f6e2e"].iter().any(|t| l.ends_with(&format!(" {t}")))).map(|l| l.to_string()).collect(); c.sort(); c };
    let on_page = credits(&d[0]);
    assert!(["5472696f", "666f7220666c757465", "416e6f6e2e"].iter().all(|t| on_page.iter().any(|l| l.ends_with(&format!(" {t}")))), "page 1's: {on_page:?}");
    assert_eq!(credits(&d[count]), on_page, "the first line's drawing: page 1's credits, where the page has them");
    assert!(d[count + 1..].iter().all(|l| credits(l).is_empty()), "none with the lines after it");
    // (its box: from the margin, the credits' top, to the line's bottom, across the page; the next 5 spaces over its top)
    let (space, margin) = (num(&pages["space"]), 12.0);
    let segs = list(&tl["segments"]);
    let (a, b) = (&segs[0]["line"], &segs[1]["line"]);
    assert!((num(&a["y"]) - margin).abs() < 1e-6 && (num(&a["x"]) - margin).abs() < 1e-6 && (num(&a["w"]) - (210.0 - 2.0 * margin)).abs() < 1e-6, "{a}");
    assert!(num(&systems[0]["y"]) > 5.0, "the line under the credits, more than 5 spaces under the margin: {}", systems[0]["y"]);
    assert!((num(&b["y"]) - (margin + (num(&systems[1]["y"]) - 5.0) * space)).abs() < 1e-6, "{b}");
    // (the first shot takes in the credits: the title's baseline in the picture, over the line; "S page scale dx dy ...",
    // "T face size bold italic x y text" in points)
    let shot: Vec<f64> = v.film.lines().find(|l| l.starts_with("S ")).unwrap().split(' ').skip(1).filter_map(|t| t.parse().ok()).collect();
    let title = d[count].iter().find(|l| l.starts_with("T Edwin ") && l.ends_with(" 5472696f")).unwrap();
    let pt: f64 = title.split(' ').nth(6).unwrap().parse().unwrap();
    let (px, line_px) = (pt * 25.4 / 72.0 * shot[1] + shot[3], (margin + num(&systems[0]["y"]) * space) * shot[1] + shot[3]);
    assert!(px > 0.0 && px < line_px, "the title in the picture, over the line: {px} {line_px} {shot:?}");
}

/// more frames than the app waits before its slow steps (app.rs's PAINT)
const PAINT_FRAMES: usize = 5;
