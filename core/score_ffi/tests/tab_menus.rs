//! The toolbar's four menus (View, Score, Layout, Filter) and the ribbon's buttons (tab_menus.rs): each menu's text on a
//! score, what's checked and greyed out as things change, an item picked, a button pressed or right-clicked, its own
//! menu under it, the » list of a narrow window; what's REAPER's (its console, a dialog) asked of it.
mod common;
use common::edit::{scale, CTRL_A};
use common::*;

fn session() -> Session { let s = Session::new(scale()); s.idle(3); s }
fn menu(s: &Session, tab: &str, pick: impl Into<Pick>) -> String { s.win(|w| w.last_menu.clear()); s.tab_menu(tab, pick); s.idle(2); s.win(|w| w.last_menu.clone()) }
fn items(text: &str) -> Vec<String> { text.split('|').filter(|t| !t.is_empty() && !t.starts_with('>')).map(|t| t.replacen('<', "", 1)).collect() }
const MARKINGS: [&str; 8] = ["Dynamics", "Hairpins", "Slurs", "Articulations", "Techniques and text", "Pedal", "Tempo marks", "Ornaments"];

#[test]
fn each_menu_on_a_score() {
    let _one = alone();
    let s = session();
    assert_eq!(menu(&s, "view", 0), "Radial note menu on right-click|!Show note palette|Focus on staves\tCtrl+F|>Score or part|!Score|<Flute|\
        Go to bar...\tCtrl+G||Settings...||Manual (in your browser)");
    assert_eq!(menu(&s, "score", 0), "Title, subtitle, composer, lyricist...|Instrument setup...|Transposed score|>Bar numbers|!Every bar|\
        At the start of each line (page mode)|Hidden||#<Back to their usual height|Infer key from notes|Technique and marking dictionary...||\
        Import MusicXML...|Export...|Export every part...");
    assert_eq!(menu(&s, "midi", 0), "Differences|Push to MIDI|Pull from MIDI|Humanize...|Quantize score...||#Close every MIDI lane",
               "the MIDI tab's: the score and its MIDI, then the lanes (none open: greyed out)");
    let got = menu(&s, "layout", 0);
    assert!(["Even layout", "Fit to page", "#Make into system", "#Make into page", "#Clear formatting", "Page setup...", "Hide empty staves"].iter().all(|x| items(&got).iter().any(|i| i == x))
            && !got.contains("hidden staff"), "no bars selected: what needs them greyed out, no Show a hidden staff: {got}");
    assert_eq!(menu(&s, "filter", 0), format!("Select all\tCtrl+A|#Select the entire page\tCtrl+Alt+A|#Select the entire system\tCtrl+Shift+A|\
        #Select every bar of the instrument\tCtrl+Alt+Shift+A||\
        >Filter by|{}|<{}", MARKINGS[..7].join("|"), MARKINGS[7]), "no bars selected: the page's, the line's, the instrument's greyed out");
}

#[test]
fn what_s_checked_follows_what_s_picked() {
    let _one = alone();
    let s = session();
    menu(&s, "view", "Show note palette");
    let off = (s.setting("palette"), s.st()["palette"].clone(), menu(&s, "view", 0).contains("|Show note palette"));
    menu(&s, "view", "Show note palette");
    assert!(off == ("0".into(), json!(false), true) && s.setting("palette") == "1" && s.st()["palette"] == true, "the palette off, saved; again: on: {off:?}");
    s.settings_click("autostart");
    assert_eq!(s.setting("autostart"), "0", "turned in Settings");
    s.key(ESC);
    assert!(s.st()["settings"].is_null(), "Esc: closed");
    menu(&s, "score", "Bar numbers>Hidden");
    let got = menu(&s, "score", 0);
    assert!(s.data("bar_numbers") == "none" && got.contains("|!Hidden") && got.contains("|Every bar"), "kept with the project, checked: {got}");
    menu(&s, "score", "Transposed score");
    assert!(s.data("written") == "1" && menu(&s, "score", 0).contains("|!Transposed score"));
    menu(&s, "midi", "Differences");
    assert!(s.st()["show_diff"] == true && s.setting("show_diff") == "1" && menu(&s, "midi", 0).starts_with("!Differences|"));
}

#[test]
fn the_bars_selected_named() {
    let _one = alone();
    let s = session();
    s.click(s.bar_point_at(1, 0.5, 1, 2.0));
    s.click_with(s.bar_point_at(2, 0.5, 1, 2.0), LMB | SHIFT);
    let got = items(&menu(&s, "layout", 0));
    assert!(["Make into system (bars 1-2)", "Make into page (bars 1-2)", "Clear formatting (bars 1-2)"].iter().all(|x| got.iter().any(|i| i == x)), "{got:?}");
    menu(&s, "layout", "Make into system (bars 1-2)");
    assert!(!s.data("breaks").is_empty() && items(&menu(&s, "layout", 0)).iter().any(|i| i == "!Make into system (bars 1-2)"), "on a line of their own, checked");
    menu(&s, "layout", "Make into system (bars 1-2)");
    assert!(s.data("breaks").is_empty() && items(&menu(&s, "layout", 0)).iter().any(|i| i == "Make into system (bars 1-2)"), "picked again: undone");
}

#[test]
fn what_s_done_outside_the_core() {
    let _one = alone();
    let s = session();
    s.act("setting", json!({ "name": "perf_log" }));
    assert!(s.win(|w| w.console.starts_with("Score Editor: frames of 50 ms")) && s.setting("perf_log") == "1", "slow frames logged: said in the console, saved: {}", s.win(|w| w.console.clone()));
    let sp = s.space();
    s.press("zoom_in");
    let up = s.space();
    s.press("zoom_out");
    assert!((up / sp - 1.15).abs() < 1e-6 && (s.space() - sp).abs() < 1e-6, "zoomed in by 15 %, and back: {sp} {up}");
    menu(&s, "score", "Instrument setup...");
    assert!(!s.st()["setup"].is_null());
    s.keys(&[ESC]);
    s.win(|w| w.last_input = None);
    menu(&s, "score", "Export...");
    assert!(!s.st()["export"].is_null() && s.win(|w| w.last_input.is_none()), "the Export panel, nothing asked yet");
    s.keys(&[ENTER]);
    assert_eq!(s.win(|w| w.last_input.clone().map(|a| a.title)).as_deref(), Some("Export the full score as SVG"), "its Export...: the file asked for");
}

/// the bars selected: (first staff, last staff) from 1, (first bar, last bar) from 0; none: no bars
fn selected(s: &Session) -> Option<((i64, i64), (i64, i64))> {
    s.front();
    let r = call!(ScoreCore_EditorBars, json!({ "id": s.id, "op": "range" }))["range"].clone();
    let at = |k: &str| num(&r[k]) as i64;
    (!r.is_null()).then(|| ((at("s1"), at("s2")), (at("m1"), at("m2"))))
}

#[test]
fn the_page_the_line_the_instrument_selected() {
    let _one = alone();
    // (a flute and a piano's grand staff, 60 bars on the pages, a line break after bar 3; a quarter note at the head of each bar)
    let bars = || {
        let notes = |p: i32| (0..60).map(|b| n(b * 4 * Q, b * 4 * Q + Q, p)).collect::<Vec<_>>();
        project(vec![track("Flute", vec![item(0.0, 120.0, &notes(72))]), track("Piano", vec![item(0.0, 120.0, &notes(48))])])
            .data("breaks", "2:line").setting("space", "5").setting("page", "1").size(1400.0, 1000.0)
    };
    let s = Session::new(bars());
    s.idle(4);
    let lines: Vec<(i64, i64, i64)> = list(&s.pages()["systems"]).iter().map(|sy| (num(&sy["m1"]) as i64 - 1, num(&sy["m2"]) as i64 - 1, num(&sy["page"]) as i64)).collect();
    let staves = list(&s.layout()["staves"]).len() as i64;
    assert!(staves == 3 && lines.len() >= 3 && lines.last().unwrap().2 >= 2, "three staves, lines on two pages or more: {staves} {lines:?}");
    let (pick, filter) = (|label: &str| { menu(&s, "filter", label); s.idle(2) }, || items(&menu(&s, "filter", 0)));
    // a bar of the second line's flute, then the line's, the page's bars
    let (l, last) = (lines[1], lines.last().unwrap().1);
    s.select_bars((1, l.0 as usize + 1), (1, l.0 as usize + 1));
    assert!(filter().iter().take(4).all(|i| !i.starts_with('#')), "a bar selected: none greyed out: {:?}", filter());
    pick("Select the entire system");
    assert_eq!(selected(&s), Some(((1, staves), (l.0, l.1))), "every staff's bars on that line");
    let page: Vec<_> = lines.iter().filter(|x| x.2 == l.2).collect();
    pick("Select the entire page");
    assert_eq!(selected(&s), Some(((1, staves), (page[0].0, page.last().unwrap().1))), "...on that page");
    // the piano's lower staff: both of the piano's, every bar
    s.select_bars((3, 2), (3, 4));
    pick("Select every bar of the instrument");
    assert_eq!(selected(&s), Some(((2, 3), (0, last))), "the piano's grand staff, the whole score");
    assert!(s.st()["input"] != true, "not in note input");
    // nothing selected: greyed, nothing done; Select all: the whole score
    s.no_bars();
    pick("Select every bar of the instrument");
    assert_eq!(selected(&s), None);
    pick("Select all");
    assert_eq!(selected(&s), Some(((1, staves), (0, last))), "Select all: every staff's every bar");
    // Focus on staves (the flute's): its own lines, as shown
    s.select_bars((1, 0), (1, 0));
    s.act("focus", json!({}));
    s.idle(3);
    let focused: Vec<(i64, i64)> = list(&s.pages()["systems"]).iter().map(|sy| (num(&sy["m1"]) as i64 - 1, num(&sy["m2"]) as i64 - 1)).collect();
    assert_eq!(s.st()["focus"], true, "focused");
    assert_eq!(list(&s.layout()["staves"]).len(), 1, "the flute alone");
    assert_ne!(focused, lines.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), "laid out afresh: other lines");
    let f = focused[1];
    s.select_bars((1, f.0 as usize), (1, f.0 as usize));
    pick("Select the entire system");
    assert_eq!(selected(&s), Some(((1, 1), f)), "the focused line's bars");
    // their keys: Ctrl+Shift+A the line, Ctrl+Alt+A the page, Ctrl+Alt+Shift+A the instruments; nothing with no bars
    let s = Session::new(bars());
    s.idle(4);
    let key = |cap: i64| { s.keys_with(&[CTRL_A], cap); s.idle(2); selected(&s) };
    assert_eq!(key(CTRL | SHIFT), None, "no bars selected: nothing");
    s.select_bars((1, l.0 as usize + 1), (1, l.0 as usize + 1));
    assert_eq!(key(CTRL | SHIFT), Some(((1, staves), (l.0, l.1))), "Ctrl+Shift+A: the line");
    assert_eq!(key(CTRL | ALT), Some(((1, staves), (page[0].0, page.last().unwrap().1))), "Ctrl+Alt+A: the page");
    s.select_bars((3, 2), (3, 2));
    assert_eq!(key(CTRL | ALT | SHIFT), Some(((2, 3), (0, last))), "Ctrl+Alt+Shift+A: the instrument");
}

/// a button of the ribbon pressed (cap: which), an item of its menu picked: the menu's text
fn press(s: &Session, id: &str, cap: i64, pick: impl Into<Pick>) -> String {
    s.win(|w| { w.last_menu.clear(); w.menu_log.clear(); w.menu = pick.into() });
    s.click_with(s.button(id).unwrap_or_else(|| panic!("no {id}")), cap);
    s.idle(2);
    s.win(|w| { w.menu = Pick::None; w.last_menu.clone() })
}

#[test]
fn the_ribbon_s_buttons() {
    let _one = alone();
    let s = Session::new(scale().size(1800.0, 700.0));
    s.idle(3);
    press(&s, "tab:score", LMB, 0);
    press(&s, "transposed", LMB, 0);
    assert!(s.data("written") == "1" && s.win(|w| w.menu_log.is_empty()), "Transposed score pressed: kept with the project, no menu");
    let got = press(&s, "bar_numbers", LMB, "Hidden");
    let under = s.win(|w| w.menu_log.first().map(|m| m.2)).unwrap_or(0) as f64;
    let b = s.ribbon_boxes().into_iter().find(|b| b["id"] == "bar_numbers").unwrap();
    assert!(got.starts_with("!Every bar|") && s.data("bar_numbers") == "none" && (under - num(&b["y"]) - num(&b["h"])).abs() < 1.0, "its own menu, just under it: {got} {under} {b}");
    let got = press(&s, "tab:view", RMB, "Show note palette");
    assert!(got.starts_with("Radial note menu") && s.st()["ribbon_tab"] == "score" && s.st()["palette"] == false, "another tab right-clicked: its menu, the tab shown kept: {got}");
    assert!(press(&s, "transposed", RMB, 0).is_empty() && s.data("written") == "1", "a button right-clicked: nothing");
    press(&s, "tab:layout", LMB, 0);
    assert!(press(&s, "make_system", LMB, 0).is_empty() && s.data("breaks").is_empty(), "a greyed out button pressed: nothing");
    press(&s, "tab:view", LMB, 0);
    press(&s, "follow", LMB, 0);
    assert!(s.st()["follow"] == false && s.setting("follow") == "0", "Follow: off, saved");
    s.win(|w| w.w = 420.0);
    s.idle(3);
    let got = press(&s, "more", LMB, 0);
    assert!(got.contains("Settings...") && got.contains("Manual (in your browser)"), "a narrow window: the buttons with no room in the » list: {got}");
}
