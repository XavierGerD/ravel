//! The score on its pages, by the editor's menus and as it's drawn: the credits, staves hidden and shown, breaks and
//! room by hand, export, sections' brackets, folders, a piano's staves and hands, the staff lines' ends.
mod common;
use common::draw::{colour, glyph, Kind, Op};
use common::place::hidden;
use common::*;

const TOOLBAR: f64 = 94.0;
/// (the score's own drawing is right of the names' column)
const LEFT: f64 = 90.0;

fn systems(s: &Session) -> Vec<Value> { list(&s.pages()["systems"]) }
/// each staff's top line on the screen, the long thin rects by fives
fn tops(ops: &[Op]) -> Vec<f64> {
    let mut ys: Vec<f64> = ops.iter().filter(|o| !o.over && o.is(Kind::Rect) && o.w > 300.0 && o.h <= 2.0 && o.y > TOOLBAR).map(|o| o.y).collect();
    ys.sort_by(f64::total_cmp);
    ys.dedup();
    ys.into_iter().step_by(5).collect()
}
fn name_menu(s: &Session, staff: usize, pick: &str) { s.menu((s.names_x(), s.staff_tops()[staff - 1] + 2.0 * num(&s.st()["sp"])), pick) }
fn last_menu(s: &Session) -> String { s.win(|w| w.last_menu.clone()) }

#[test]
fn the_credits() {
    let _one = alone();
    let s = Session::new(orchestra().size(1100.0, 624.0));
    let first = |s: &Session| s.placed().system_rect(&systems(s)[0]).1;
    let plain = first(&s);
    s.type_in("Symphony No. 1|in C|J. Doe|A. Poet");
    s.tab_menu("score", "Title, subtitle");
    s.idle(3);
    assert_eq!(["title", "subtitle", "composer", "lyricist"].map(|k| s.data(&format!("credit_{k}"))), ["Symphony No. 1", "in C", "J. Doe", "A. Poet"]);
    let ops = s.ops();
    let of = |t: &str| ops.iter().find(|o| o.text(t) && o.face == "Times New Roman").unwrap_or_else(|| panic!("no {t}"));
    let (t, sub, comp, lyr) = (of("Symphony No. 1"), of("in C"), of("J. Doe"), of("A. Poet"));
    assert!(t.size > sub.size && sub.size > comp.size && t.y < sub.y && sub.y < comp.y, "the title largest, the subtitle under it, the others under them");
    assert!((comp.y - lyr.y).abs() < 1.0 && lyr.x < t.x && t.x < comp.x, "the lyricist left, the composer right");
    assert!(first(&s) > plain + 5.0 && tops(&ops)[0] > comp.y + comp.size, "the first line under them");
}

#[test]
fn an_instrument_selected_by_its_name() {
    let _one = alone();
    let s = Session::new(orchestra());
    name_menu(&s, 4, "Select this instrument");
    assert!(s.notes_of(4).iter().all(|n| n.sel), "the piano's, on both staves");
    assert!((1..4).all(|t| s.notes_of(t).iter().all(|n| !n.sel)), "no other");
}

// ---- staves hidden on a line ----

/// 30 bars: a flute and a clarinet, an oboe with notes in bar 1 alone (and a bassoon)
fn winds(bassoon: bool) -> Project {
    let mut tracks = vec![track("Flute", vec![item(0.0, 60.0, &run_of(0, 120, |i| 72 + i % 5))]), track("Oboe", vec![item(0.0, 60.0, &[n(0, 2 * Q, 67)])]),
                          track("Clarinet", vec![item(0.0, 60.0, &run_of(0, 120, |i| 64 - i % 4))])];
    if bassoon { tracks.push(track("Bassoon", vec![item(0.0, 60.0, &[n(0, 2 * Q, 48)])])) }
    project(tracks).setting("space", "5")
}
fn hidden_lines(s: &Session) -> Vec<Vec<usize>> { systems(s).iter().map(hidden).collect() }
fn bar_5(s: &Session) -> usize { systems(s).iter().position(|l| num(&l["m1"]) <= 5.0 && num(&l["m2"]) >= 5.0).unwrap() }
fn hide(s: &Session, staff: usize) { s.click(s.bar_point_at(5, 0.6, staff, 2.0)); s.tab_menu("layout", "Hide empty staves"); s.idle(3) }

#[test]
fn empty_staves_hidden_and_shown() {
    let _one = alone();
    let s = Session::new(winds(false));
    let before = systems(&s);
    s.tab_menu("layout", "Hide empty staves");
    s.idle(2);
    assert!(s.data("hide_staves").is_empty() && hidden_lines(&s).iter().all(Vec::is_empty), "nothing selected: nothing hidden");
    assert_eq!(s.notice().as_deref(), Some("Hide empty staves: select bars first."));
    // bar 5 of the oboe
    hide(&s, 2);
    let (kept, k, after) = (s.data("hide_staves"), bar_5(&s), systems(&s));
    assert_eq!(kept, format!("4:{}:0", guid(1)), "kept with the project");
    assert!(hidden_lines(&s).iter().enumerate().all(|(i, h)| *h == if i == k { vec![2] } else { vec![] }), "its line without it, the others whole: {:?}", hidden_lines(&s));
    let v = |l: &[Value], i: usize, f: &str| l[i][f].as_f64().unwrap_or_else(|| num(&s.layout()["height"]));
    assert!(v(&after, k, "h") < v(&before, k, "h") - 3.0, "that line shorter");
    assert_eq!(v(&after, k + 1, "page"), v(&after, k, "page"));
    assert!(near(v(&before, k + 1, "y") - v(&after, k + 1, "y"), v(&before, k, "h") - v(&after, k, "h")), "the next one up by as much");
    // shown again, from the ones the line hides
    s.select_bars((1, 4), (1, 4));
    s.tab_menu("layout", "Show a hidden staff>Oboe");
    s.idle(3);
    assert!(last_menu(&s).contains(">Show a hidden staff|<Oboe"), "{}", last_menu(&s));
    assert!(s.data("hide_staves").is_empty() && hidden_lines(&s).iter().all(Vec::is_empty));
}

#[test]
fn one_staff_hidden_after_another() {
    let _one = alone();
    let s = Session::new(winds(true));
    hide(&s, 2);
    let (one, k) = (s.data("hide_staves"), bar_5(&s));
    let h1 = num(&systems(&s)[k]["h"]);
    // (the bassoon where the line has closed up)
    hide(&s, 4);
    let two = s.data("hide_staves");
    assert!(two.split(' ').count() == 2 && two.split(' ').any(|x| x == one), "{one}, then {two}");
    assert_eq!(hidden_lines(&s)[k], [2, 4]);
    assert!(num(&systems(&s)[k]["h"]) < h1 - 3.0, "the line shorter again");
    s.select_bars((1, 4), (1, 4));
    s.tab_menu("layout", "Show a hidden staff>Bassoon");
    assert!(last_menu(&s).contains(">Show a hidden staff|Oboe|<Bassoon"), "only the ones hidden there: {}", last_menu(&s));
    assert_eq!(s.data("hide_staves"), one, "the bassoon back, the oboe still hidden");
}

#[test]
fn all_staves_shown_again() {
    let _one = alone();
    let mut p = winds(false).data("hide_staves", &format!("4:{}:0 8:{}:0", guid(1), guid(2)));
    p.tracks[0] = p.tracks[0].clone().data("hidden", "1");
    let s = Session::new(p);
    s.idle(3);
    let unhide = s.texts().into_iter().find(|o| o.y < TOOLBAR && o.s == "Unhide all").expect("on the ribbon's Layout tab");
    s.click((unhide.x + 3.0, unhide.y + 3.0));
    assert_eq!((s.data("hide_staves").as_str(), s.undo().last().map(String::as_str)), ("", Some("show all staves")));
    assert_eq!(s.track_data(0, "hidden"), "1", "an instrument hidden everywhere stays so");
}

#[test]
fn an_older_score_s_hidden_bar() {
    let _one = alone();
    // (a bar alone: every empty staff of its line)
    let s = Session::new(winds(false).data("hide_staves", "4"));
    s.idle(2);
    let k = bar_5(&s);
    assert!(k > 0 && hidden_lines(&s).iter().enumerate().all(|(i, h)| *h == if i == k { vec![2] } else { vec![] }), "{:?}", hidden_lines(&s));
}

/// strings in a folder, the violin with notes in bars 1 and 2 alone, its staff hidden on bar 5's line
fn strings() -> Project {
    let part = |base: i64, to: i64| vec![item(0.0, 24.0, &run_of(0, to, |i| base + (i * 2) % 7))];
    project(vec![track("Strings", vec![]), track("Violin", part(74, 8)).within(0), track("Viola", part(62, 48)).within(0), track("Cello", part(48, 48)).within(0)])
        .data("hide_staves", &format!("4:{}:0", guid(1))).size(1100.0, 624.0)
}

#[test]
fn a_section_s_first_staff_hidden() {
    let _one = alone();
    let s = Session::new(strings());
    s.idle(3);
    let (p, sp) = (s.placed(), num(&s.st()["sp"]));
    let l = p.systems();
    let k = l.iter().position(|sy| hidden(sy) == [1]).expect("a line without the violin");
    let (above, own) = (p.system_rect(&l[k - 1]), p.system_rect(&l[k]));
    let place = |o: &Op| if o.is_music() { o.base() } else { o.y };
    let ops: Vec<Op> = s.ops().into_iter().filter(|o| !o.over && (o.is_music() || o.is(Kind::Rect)) && place(o) >= above.1 + above.3 && place(o) <= own.1 + own.3).collect();
    let lines = tops(&ops);
    assert_eq!(lines.len(), 2, "the viola and the cello");
    assert!(ops.iter().filter(|o| o.is_music()).all(|o| o.base() > lines[0] - 3.0 * sp), "nothing of the violin's at its start");
    let bars: Vec<f64> = ops.iter().filter(|o| o.is(Kind::Rect) && o.w < sp && o.h > 3.0 * sp).map(|o| o.y).collect();
    assert!(!bars.is_empty() && bars.iter().all(|&y| y >= lines[0] - 0.01), "its barlines from the viola down: {bars:?} {lines:?}");
    // the bar's menu knows which ones the line hides
    let bar = num(&l[k]["m1"]) as i64;
    s.win(|w| w.menu = Pick::None);
    s.act("bar_menu", json!({ "m": bar, "staff": 1, "x": 0 }));
    assert!(last_menu(&s).contains("|>Show a hidden staff (this line)|") && last_menu(&s).contains("|<Violin"), "{}", last_menu(&s));
}

// ---- breaks, room by hand ----

/// 30 bars of a flute's quarter each, an oboe's note in bar 1
fn sparse() -> Project {
    let fl: Vec<N> = (0..30).map(|b| n(b * 4 * Q, b * 4 * Q + Q, 72)).collect();
    project(vec![track("Flute", vec![item(0.0, 60.0, &fl)]), track("Oboe", vec![item(0.0, 60.0, &[n(0, 2 * Q, 67)])])]).setting("space", "5")
}
/// each line's top on the screen
fn line_tops(p: Project) -> Vec<f64> {
    let s = Session::new(p);
    s.idle(2);
    let p = s.placed();
    p.systems().iter().map(|l| p.system_rect(l).1).collect()
}

#[test]
fn breaks_by_hand() {
    let _one = alone();
    let s = Session::new(sparse());
    s.idle(2);
    assert!(num(&systems(&s)[0]["m2"]) > 2.0);
    s.menu(s.bar_point(2), "Line break after this bar");
    s.idle(3);
    assert_eq!(s.data("breaks"), "1:line", "kept with the project: after bar 2 (from 0)");
    assert_eq!(num(&systems(&s)[0]["m2"]), 2.0, "the first line ends there");
    let p = s.placed();
    let on_first = s.heads().into_iter().filter(|&h| p.system_at(h) == 1).count();
    assert_eq!(on_first, 3, "a note a bar, and the oboe's");
    drop(s);
    let (plain, paged) = (line_tops(sparse()), line_tops(sparse().data("breaks", "1:page")));
    assert!(plain[1] > plain[0] && paged[1] == paged[0], "a page break: the next line at the top of the next page");
}

#[test]
fn room_over_a_line() {
    let _one = alone();
    let broken = line_tops(sparse().data("breaks", "1:line"));
    let spaced = line_tops(sparse().data("breaks", "1:line").data("line_gaps", "2:line=2;"));
    assert_eq!(spaced[0], broken[0]);
    assert!(near(spaced[1] - broken[1], 10.0) && near(spaced[2] - broken[2], 10.0), "2 spaces, 5 px each, the next lines too: {broken:?} {spaced:?}");
    // (the old setting for every line: read no more)
    assert_eq!(line_tops(sparse().data("system_gap", "2")), line_tops(sparse()));
}

#[test]
fn room_below_a_staff() {
    let _one = alone();
    let s = Session::new(sparse());
    let t0 = tops(&s.ops());
    name_menu(&s, 1, "Space below this staff>More");
    s.idle(3);
    let t1 = tops(&s.ops());
    assert_eq!(s.track_data(0, "gap"), "1", "kept with the track");
    assert!(near((t1[1] - t1[0]) - (t0[1] - t0[0]), 5.0), "a space more: {t0:?} {t1:?}");
}

#[test]
fn the_selection_on_a_staff_moved() {
    let _one = alone();
    let part = |p: i32| vec![item(0.0, 24.0, &(0..12).map(|b| n(b * 4 * Q, (b + 1) * 4 * Q, p)).collect::<Vec<_>>())];
    let s = Session::new(project(vec![track("Strings", vec![]), track("Violin", part(72)).within(0), track("Cello", part(48)).within(0)]).data("line_gaps", &format!("0:{}:0=6;", guid(2))));
    s.select_bars((2, 0), (2, 0));
    let sel = colour("sel");
    let boxes: Vec<Op> = s.ops().into_iter().filter(|o| o.over && o.is(Kind::Rect) && o.coloured(sel) && near(o.c[3], 0.1)).collect();
    assert_eq!(boxes.len(), 1, "one box: {boxes:?}");
    // (a space above its top line, as that staff is moved)
    let (p, l) = (s.placed(), systems(&s));
    let want = p.system_rect(&l[0]).5 + (num(&p.lay["staves"][1]["top"]) - 1.0 - p.staff_dy(&l[0], 2).unwrap()) * p.sp;
    assert!((boxes[0].y - want).abs() <= 1.0, "with its staff: {} not {want}", boxes[0].y);
}

#[test]
fn a_bar_selected_is_boxed_on_its_line_only() {
    let _one = alone();
    let s = Session::new(sparse());
    s.idle(2);
    let l = systems(&s);
    let bar = num(&l[1]["m1"]) as usize + 1;
    s.click(s.bar_point_at(bar, 0.8, 1, 2.0));
    let sel = colour("sel");
    let boxes: Vec<Op> = s.ops().into_iter().filter(|o| o.is(Kind::Frame) && o.coloured(sel)).collect();
    assert_eq!(boxes.len(), 1, "{boxes:?}");
    assert_eq!(s.placed().system_at((boxes[0].x, boxes[0].y + 5.0)), 2);
}

#[test]
fn bars_of_rest_joined_for_parts() {
    let _one = alone();
    let mut fl = run_of(0, 8, |i| 72 + i % 5);
    fl.extend(run_of(24, 32, |i| 72 + i % 5));
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 16.0, &fl)]), track("Oboe", vec![item(0.0, 16.0, &[n(0, 4 * Q, 67)])])]).setting("space", "7"));
    s.idle(2);
    let look = |s: &Session| {
        let ops = s.ops();
        let mut numbers: Vec<i64> = ops.iter().filter(|o| !o.over && o.is(Kind::Text) && o.face == "Arial").filter_map(|o| o.s.parse().ok()).collect();
        numbers.sort();
        let bars = ops.iter().filter(|o| !o.over && o.is(Kind::Rect) && (3.0..=6.0).contains(&o.h) && o.w > 30.0).count();
        (numbers, bars)
    };
    let (numbers, bars) = look(&s);
    assert!(bars == 0 && [4, 5, 6].iter().all(|k| numbers.contains(k)), "in the score, every bar: {numbers:?}");
    call!(ScoreCore_EditorFrame, json!({ "id": s.id, "op": "edited", "multirest": true }));
    let (numbers, bars) = look(&s);
    assert_eq!(bars, 2, "in a part, bars 3 to 6 one, a thick line on each staff");
    assert!(numbers.contains(&3) && numbers.contains(&7) && ![4, 5, 6].iter().any(|k| numbers.contains(k)), "{numbers:?}");
}

// ---- export ----

#[test]
fn exported() {
    let _one = alone();
    let dir = folder("export");
    let to = |f: &str| dir.join(f).to_str().unwrap().to_string();
    let p = || orchestra().data("credit_title", "Symphony No. 1");
    let s = Session::new(p());
    s.idle(3);
    s.type_in(&to("score"));
    s.tab_menu("score", "Export");
    assert!(s.win(|w| w.last_input.is_none()), "the Export panel first");
    s.act("export_go", json!({ "fmt": "svg" }));
    assert_eq!(s.win(|w| w.last_input.clone()).unwrap().title, "Export the full score as SVG");
    let svg = std::fs::read_to_string(to("score.svg")).expect("the page's SVG");
    assert!(svg.contains("width=\"210.000mm\"") && svg.contains("Symphony No. 1"));
    assert!(svg.matches(glyph::BLACK).count() >= 10 && svg.matches("<rect").count() > 20, "its notes and staff lines");
    drop(s);
    // with macOS's extension: the page's drawing handed over
    let s = Session::with(p(), |w, _| w.exports = Some(vec![]));
    s.idle(3);
    s.type_in(&to("score"));
    s.tab_menu("score", "Export");
    s.key(13);                                      // (Export..., PDF as it offers with the extension)
    let made = s.win(|w| w.exports.clone().unwrap());
    assert_eq!(made.len(), 1);
    assert_eq!((made[0].fmt.as_str(), made[0].out.clone()), ("pdf", to("score.pdf")));
    let l = &made[0].list;
    assert!(l.starts_with("P 595.276 841.890") && l.contains("\nR ") && (l.contains("\nE Leland ") || l.contains("\nT Leland ")) && l.contains("\nG "), "{}", &l[..80.min(l.len())]);
    assert!(!dir.join("score.scorelist.txt").exists(), "its list's file taken away after");
}

/// the other subsets (export.rs's Subset): the full score from a part shown, the parts chosen, the score and every
/// part, as REAPER's dialog asks for them and as files
#[test]
fn exported_subsets() {
    let _one = alone();
    let dir = folder("export_subsets");
    let to = |f: &str| dir.join(f).to_str().unwrap().to_string();
    let read = |f: &str| std::fs::read_to_string(to(f)).unwrap_or_else(|_| panic!("no {f}"));
    let files = |start: &str| {
        let mut l: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|f| f.starts_with(start)).collect();
        l.sort();
        l
    };
    // (the panel opened for these facts, Export... in this format, the dialog answered with this file: its title and
    // the file offered)
    let export = |s: &Session, facts: Value, typed: &str| {
        let (path, fmt) = typed.rsplit_once('|').unwrap();
        s.type_in(path);
        let mut open = facts.clone();
        open["dir"] = json!(dir.to_str().unwrap());
        s.act("export", open);
        let mut go = facts;
        go["fmt"] = json!(fmt);
        s.act("export_go", go);
        s.idle(2);
        let asked = s.win(|w| w.last_input.clone()).unwrap();
        (asked.title, asked.defaults[0].rsplit('/').next().unwrap_or("").to_string())
    };
    let s = Session::new(orchestra().data("credit_title", "Trio"));
    s.idle(3);
    export(&s, json!({}), &format!("{}|svg", to("score")));
    s.act("show_part", json!({ "tracks": [2] }));
    s.idle(3);
    assert_eq!(s.pages()["credits"]["part"], "Violas");

    assert_eq!(export(&s, json!({}), &format!("{}|svg", to("part"))), ("Export the score as SVG".into(), "Trio - Violas".into()), "the view shown: the part");
    assert_eq!(export(&s, json!({ "subset": "score" }), &format!("{}|svg", to("full"))), ("Export the full score as SVG".into(), "Trio".into()));
    assert!(read("full.svg") == read("score.svg") && read("part.svg") != read("score.svg"), "the full score from a part: as from the score");
    assert_eq!(s.notice().as_deref(), Some(format!("Exported: {}", to("full.svg")).as_str()));

    let chosen = json!({ "subset": "chosen", "only": ["Piano", "Violas"] });
    assert_eq!(export(&s, chosen, &format!("{}|musicxml", to("some"))), ("Export the parts chosen as MusicXML".into(), "Trio".into()));
    assert_eq!(files("some"), ["some - Piano.musicxml", "some - Violas.musicxml"]);
    assert_eq!(s.notice().as_deref(), Some(format!("Exported: 2 parts: {} ...", to("some - Violas.musicxml")).as_str()), "in the score's order");
    export(&s, json!({ "subset": "chosen", "only": ["Oboe"] }), &format!("{}|svg", to("none")));
    assert!(files("none").is_empty(), "a part that isn't there: nothing");
    assert_eq!(s.said().as_deref(), Some("Export failed: None of the parts chosen is in the score."));

    assert_eq!(export(&s, json!({ "subset": "all" }), &format!("{}|svg", to("all"))).0, "Export the score and every part as SVG");
    assert_eq!(files("all"), ["all - Cellos.svg", "all - Piano.svg", "all - Violas.svg", "all - Violins I.svg", "all.svg"]);
    assert!(read("all.svg") == read("score.svg") && read("all - Violas.svg") == read("part.svg"), "each as it's exported alone");
    assert_eq!(s.notice().as_deref(), Some(format!("Exported: the score and 4 parts: {} ...", to("all.svg")).as_str()));
    assert_eq!(s.pages()["credits"]["part"], "Violas", "the part shown as before");

    // (there already: asked first, the score's file named)
    export(&s, json!({ "subset": "all" }), &format!("{}|svg", to("all")));
    assert_eq!(s.said().as_deref(), Some(format!("{} is there already. Replace it?", to("all.svg")).as_str()));
    std::fs::remove_file(to("all.svg")).unwrap();
    s.say_yes(true);
    s.idle(2);
    assert_eq!(read("all.svg"), read("score.svg"), "replaced");
    drop(s);

    // with macOS's extension: each one's drawing list handed over
    let s = Session::with(orchestra().data("credit_title", "Trio"), |w, _| w.exports = Some(vec![]));
    s.idle(3);
    export(&s, json!({ "subset": "all", "pdf": true }), &format!("{}|pdf", to("mac")));
    let outs: Vec<String> = s.win(|w| w.exports.clone().unwrap()).into_iter().map(|e| e.out).collect();
    assert_eq!(outs, ["mac.pdf", "mac - Violins I.pdf", "mac - Violas.pdf", "mac - Cellos.pdf", "mac - Piano.pdf"].map(to));
    assert_eq!(s.notice().as_deref(), Some(format!("Exported: the score and 4 parts: {} ...", to("mac.pdf")).as_str()));
    assert!(files("mac").is_empty(), "the lists let go");
}

/// the Export panel itself: drawn over the score, its choices clicked, Export... and Esc
#[test]
fn export_panel() {
    let _one = alone();
    let dir = folder("export_panel");
    let to = |f: &str| dir.join(f).to_str().unwrap().to_string();
    let s = Session::new(orchestra().data("credit_title", "Trio"));
    s.idle(3);
    let texts = |s: &Session| { s.idle(1); s.texts().into_iter().map(|o| o.s).collect::<Vec<_>>() };
    let at = |c: &Value| (num(&c["x"]) + num(&c["w"]) / 2.0, num(&c["y"]) + num(&c["h"]) / 2.0);
    // (the cell with this text, by the row and column it was drawn in)
    let cell = |s: &Session, row: u64, col: &str| list(&s.st()["export"]["cells"]).into_iter().find(|c| c["row"] == row && c["col"] == col).unwrap_or_else(|| panic!("no cell {row} {col}"));

    s.tab_menu("score", "Export");
    s.idle(2);
    let t = texts(&s);
    for w in ["Export", "Format", "SVG", "PDF", "MusicXML", "Full score", "Every part", "Parts chosen", "Score and parts", "Cancel", "Export...", "PDF and PNG need the macOS extension."] {
        assert!(t.iter().any(|x| x == w), "{w} drawn: {t:?}");
    }
    assert_eq!((s.st()["export"]["fmt"].as_str(), s.win(|w| w.last_input.is_none())), (Some("svg"), true), "no extension: SVG offered; nothing asked yet");
    assert!(list(&s.st()["export"]["cells"]).iter().all(|c| !(c["row"] == 1 && c["col"] == "b")), "PDF can't be clicked");

    s.click(at(&cell(&s, 1, "d")));                // MusicXML
    s.click(at(&cell(&s, 2, "c")));                // Parts chosen
    assert_eq!((s.st()["export"]["fmt"].as_str(), s.st()["export"]["what"].as_str()), (Some("musicxml"), Some("chosen")));
    let t = texts(&s);
    assert!(t.iter().any(|x| x == "Parts") && t.iter().any(|x| x == "Violas") && t.iter().any(|x| x == "Check the parts to export."), "{t:?}");
    s.key(ENTER);
    assert_eq!(s.said().as_deref(), Some("Check the parts to export first."));
    assert!(!s.st()["export"].is_null() && s.win(|w| w.last_input.is_none()), "kept open, nothing asked");
    s.say_yes(true);
    s.idle(1);
    s.click(at(&cell(&s, 4, "b")));                // (row 4: the parts, in the score's order; b: Violas, the second)
    s.click(at(&cell(&s, 4, "a")));
    assert_eq!(s.st()["export"]["chosen"], json!(["Violins I", "Violas"]));
    s.click(at(&cell(&s, 4, "a")));
    assert_eq!(s.st()["export"]["chosen"], json!(["Violas"]), "clicked again: not chosen");

    s.type_in(&to("trio"));
    s.click(at(&s.st()["export"]["done"]));
    assert!(s.st()["export"].is_null(), "Export...: closed");
    assert_eq!(s.win(|w| w.last_input.clone()).unwrap().title, "Export the parts chosen as MusicXML");
    assert!(dir.join("trio - Violas.musicxml").exists() && !dir.join("trio - Violins I.musicxml").exists());

    s.tab_menu("score", "Export");
    s.idle(2);
    assert_eq!((s.st()["export"]["fmt"].as_str(), s.st()["export"]["what"].as_str()), (Some("musicxml"), Some("chosen")), "as it was last");
    s.key(ESC);
    assert!(s.st()["export"].is_null(), "Esc: closed");
    s.tab_menu("score", "Export every part");
    s.idle(2);
    assert_eq!(s.st()["export"]["what"].as_str(), Some("parts"));
    s.click(at(&s.st()["export"]["cancel"]));
    assert!(s.st()["export"].is_null() && dir.read_dir().unwrap().count() == 1, "Cancel: closed, nothing more written");
}

// ---- instruments: sections, folders, a piano ----

#[test]
fn a_section_s_bracket() {
    let _one = alone();
    let s = Session::new(orchestra());
    s.idle(3);
    let (ops, sp) = (s.ops().into_iter().filter(|o| !o.over).collect::<Vec<_>>(), num(&s.st()["sp"]));
    let t = tops(&ops);
    let bottom = t[2] + 4.0 * sp;                             // (the cellos')
    let span = |o: &Op, k: usize| { let v = o.pts.iter().skip(k).step_by(2); (v.clone().copied().fold(f64::MAX, f64::min), v.copied().fold(f64::MIN, f64::max)) };
    let left: Vec<&Op> = ops.iter().filter(|o| o.is(Kind::Tri) && o.pts[0] < 250.0).collect();
    let thick: Vec<((f64, f64), (f64, f64))> = left.iter().map(|o| (span(o, 0), span(o, 1))).filter(|(_, y)| y.1 - y.0 > 100.0).collect();
    assert!(!thick.is_empty() && thick.iter().all(|(x, _)| (3.0..=6.0).contains(&(x.1 - x.0))), "its line, filled as its horns: {thick:?}");
    let (from, to) = (thick.iter().map(|b| b.1 .0).fold(f64::MAX, f64::min), thick.iter().map(|b| b.1 .1).fold(f64::MIN, f64::max));
    assert!((from - t[0]).abs() <= 2.0 && (to - bottom).abs() <= 2.0, "from the violins' top line to the cellos' last: {from} {to}, {t:?}");
    assert!(left.len() >= 2 * 2 * 24, "its horns and the piano's brace: {}", left.len());
    let bars: Vec<&Op> = ops.iter().filter(|o| o.is(Kind::Rect) && o.w <= 2.0 && o.x > 400.0 && o.h > 30.0).collect();
    assert!(bars.iter().any(|o| (o.y - t[0]).abs() <= 1.0 && (o.y + o.h - bottom).abs() <= 1.0), "its barlines through it");
    assert!(!bars.iter().any(|o| o.y < t[2] && o.y + o.h > t[3]), "not into the piano");
}

#[test]
fn staff_lines_end_at_the_last_barline() {
    let _one = alone();
    let mut seen = 0;
    for sp in [4.0, 5.0, 6.5, 7.0, 9.0, 12.3, 18.0, 30.0] {
        let s = Session::new(orchestra().setting("space", &sp.to_string()));
        s.idle(3);
        // (black: the score's)
        let ops: Vec<Op> = s.ops().into_iter().filter(|o| !o.over && o.is(Kind::Rect) && o.colour().iter().all(|&c| c < 0.1)).collect();
        let lines: Vec<&Op> = ops.iter().filter(|o| o.h <= 3.0 && o.w > 100.0).collect();
        let end = lines.iter().map(|o| o.x + o.w).fold(0.0, f64::max);
        if lines.is_empty() || end > 1099.5 { continue }      // (cut by the window's edge)
        let bar = ops.iter().filter(|o| o.h > 3.0 * sp && o.w < 0.7 * sp + 2.0).map(|o| o.x + o.w).fold(0.0, f64::max);
        assert!((end - bar).abs() < 1e-6, "at {sp}: {end}, the barline's edge {bar}");
        seen += 1;
    }
    assert!(seen >= 5, "{seen} zooms seen whole");
}

#[test]
fn folders_are_set_apart() {
    let _one = alone();
    let part = |name: &str, folder: usize| track(name, vec![item(0.0, 4.0, &run_of(0, 8, |_| 72))]).within(folder);
    let p = || project(vec![track("Winds", vec![]), part("Flute 1", 0), part("Flute 2", 0), track("Strings", vec![]), part("Violin 1", 3), part("Violin 2", 3)]).setting("space", "9");
    let gaps = |p: Project| { let s = Session::new(p); s.idle(2); let t = tops(&s.ops()); [t[1] - t[0], t[2] - t[1], t[3] - t[2]] };
    let by = |a: f64, b: f64, spaces: f64| assert!((a - b - spaces * 9.0).abs() < 0.5, "{a}, {b}: {spaces} spaces asked");
    let d = gaps(p());
    by(d[0], d[2], 0.0);
    by(d[1], d[0], 3.0);
    let own = || p().setting("default_staff_gap", "2").setting("default_group_gap", "5");
    let c = gaps(own());
    by(c[0], d[0], 2.0);
    by(c[1], c[0], 5.0);
    // (a staff's own 0 over the default)
    let mut zero = own();
    zero.tracks[1] = zero.tracks[1].clone().data("gap", "0");
    by(gaps(zero)[0], d[0], 0.0);
}

fn clefs(s: &Session) -> Vec<String> {
    let mut l: Vec<Op> = s.ops().into_iter().filter(|o| !o.over && o.is_music() && o.x > LEFT && [glyph::CLEF_G, glyph::CLEF_F].contains(&o.s.as_str())).collect();
    l.sort_by(|a, b| a.y.total_cmp(&b.y));
    l.into_iter().map(|o| o.s).collect()
}
#[test]
fn each_staff_of_a_piano_its_clef() {
    let _one = alone();
    let p = || project(vec![track("Piano", vec![item(0.0, 8.0, &[n(0, 3840, 72), n(0, 3840, 50)])])]);
    let s = Session::new(p());
    assert_eq!(clefs(&s), [glyph::CLEF_G, glyph::CLEF_F]);
    name_menu(&s, 2, "Clef (lower staff)>Treble");
    s.idle(2);
    assert!(last_menu(&s).contains("One staff"), "{}", last_menu(&s));
    assert_eq!((s.track_data(0, "clef_lower").as_str(), s.track_data(0, "clef_upper").as_str()), ("treble", ""), "the lower one's alone");
    assert_eq!(clefs(&s), [glyph::CLEF_G, glyph::CLEF_G]);
    drop(s);
    let s = Session::new(p());
    name_menu(&s, 2, "One staff (automatic clef)");
    s.idle(2);
    assert_eq!((s.track_data(0, "clef").as_str(), clefs(&s).len()), ("single", 1));
}

fn names_drawn(s: &Session, of: &[&str]) -> Vec<String> { s.texts().into_iter().filter(|o| of.contains(&o.s.as_str())).map(|o| o.s).collect() }
#[test]
fn tracks_grouped_under_a_brace() {
    let _one = alone();
    let part = |name: &str, notes: &[N]| track(name, vec![item(0.0, 8.0, notes)]).data("group", "g");
    let s = Session::new(project(vec![part("Piano RH", &[n(0, 960, 72), n(960, 1920, 76)]), part("Piano LH", &[n(0, 1920, 48)])]));
    assert_eq!(names_drawn(&s, &["Piano RH", "Piano LH"]), ["Piano RH"], "one instrument, the first one's name");
    assert!(s.shown().iter().filter(|o| o.is(Kind::Tri)).count() > 20, "its brace");
    name_menu(&s, 1, "Ungroup");
    assert_eq!([0, 1].map(|t| s.track_data(t, "group")), ["", ""]);
    drop(s);
    let s = Session::new(orchestra());
    name_menu(&s, 1, "Group with the next instrument");
    let g = s.track_data(1, "group");
    assert!(!g.is_empty() && g == s.track_data(2, "group") && s.track_data(3, "group").is_empty());
}

const PEDAL_AND_F: [C; 3] = [C { t: 0, cc: 11, v: 96, shape: 0, chan: 0 }, C { t: 0, cc: 64, v: 127, shape: 0, chan: 0 }, C { t: 1900, cc: 64, v: 0, shape: 0, chan: 0 }];
#[test]
fn a_piano_written_as_a_folder() {
    let _one = alone();
    let hand = |name: &str, notes: &[N]| track(name, vec![item(0.0, 8.0, notes).ccs(&PEDAL_AND_F)]).within(0);
    let s = Session::new(project(vec![track("Piano", vec![]), hand("R.H.", &[n(0, 960, 72), n(960, 1920, 76)]), hand("L.H.", &[n(0, 1920, 64)])]));
    assert_eq!((names_drawn(&s, &["Piano", "R.H.", "L.H."]), clefs(&s)), (vec!["Piano".to_string()], vec![glyph::CLEF_G.to_string(), glyph::CLEF_F.to_string()]));
    let of = |k: &str| s.marks_of(k).iter().map(|m| m["staff"].as_i64().unwrap()).collect::<Vec<_>>();
    assert_eq!((of("dyn"), of("pedal")), (vec![1], vec![2]), "both hands' own: one f, for the top staff; one pedal, for the bottom one");
    let ops = s.ops();
    let f: Vec<&Op> = ops.iter().filter(|o| !o.over && o.is(Kind::Text) && o.face == "Leland Text").collect();
    let peds: Vec<&Op> = ops.iter().filter(|o| !o.over && [glyph::PED, glyph::PED_UP].contains(&o.s.as_str())).collect();
    assert!(f.len() == 1 && peds.len() == 2 && peds.iter().all(|p| f[0].y < p.y), "{f:?} {peds:?}");
}

#[test]
fn a_piano_split_into_its_hands() {
    let _one = alone();
    let s = Session::new(project(vec![
        track("Ensemble", vec![]), track("Violins", vec![item(0.0, 8.0, &[n(0, 960, 76)])]).within(0),
        track("Piano", vec![item(0.0, 8.0, &[n(0, 960, 72), n(0, 960, 48), n(960, 1920, 76), n(960, 1920, 43)]).ccs(&PEDAL_AND_F)]).within(0)]));
    name_menu(&s, 3, "Split into R.H. and L.H.");
    s.idle(3);
    let tracks: Vec<(String, f64, String)> = (0..s.h.track_count().unwrap() as usize).map(|i| {
        let t = s.track(i);
        (s.h.track_name(t).unwrap(), s.h.track_value(t, "I_FOLDERDEPTH").unwrap(), s.h.track_parent(t).map_or(String::new(), |p| s.h.track_name(p).unwrap()))
    }).collect();
    let is = |n: &str, d: f64, p: &str| (n.to_string(), d, p.to_string());
    assert_eq!(tracks, [is("Ensemble", 1.0, ""), is("Violins", 0.0, "Ensemble"), is("Piano", 1.0, "Ensemble"), is("R.H.", 0.0, "Piano"), is("L.H.", -2.0, "Piano")]);
    let pitches = |t: usize| { let mut l: Vec<i32> = s.notes_of(t).iter().map(|n| n.p).collect(); l.sort(); l };
    assert_eq!((pitches(3), pitches(4)), (vec![72, 76], vec![43, 48]));
    assert_eq!(s.h.ccs(s.clips(4)[0]).len(), 3, "the controllers in both");
    // the left hand played by the right one's instrument, not sent to the folder
    let state: Value = serde_json::from_str(&s.h.state()).unwrap();
    assert!(!state["tracks"][4]["send"].is_null(), "{}", state["tracks"][4]);
    assert_eq!(s.h.track_value(s.track(4), "B_MAINSEND"), Some(0.0));
    assert_eq!(names_drawn(&s, &["Piano", "R.H.", "L.H."]), ["Piano"], "still one braced piano");
    assert_eq!(s.undo(), ["split into R.H. and L.H."]);
}
