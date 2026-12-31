//! The toolbar's four menus (View, Score, Layout, Filter) and the ribbon's buttons (tab_menus.rs): each menu's text on a
//! score, what's checked and greyed out as things change, an item picked, a button pressed or right-clicked, its own
//! menu under it, the » list of a narrow window; what's REAPER's (its console, a dialog) asked of it.
mod common;
use common::edit::scale;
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
        Differences|Push to MIDI|Pull from MIDI|Humanize...||Import MusicXML...|Export...|Export every part...");
    let got = menu(&s, "layout", 0);
    assert!(["Even layout", "Fit to page", "#Make into system", "#Make into page", "#Clear formatting", "Page setup...", "Hide empty staves"].iter().all(|x| items(&got).iter().any(|i| i == x))
            && !got.contains("hidden staff"), "no bars selected: what needs them greyed out, no Show a hidden staff: {got}");
    assert_eq!(menu(&s, "filter", 0), format!("Select all\tCtrl+A||>Filter by|{}|<{}", MARKINGS[..7].join("|"), MARKINGS[7]));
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
    menu(&s, "score", "Differences");
    assert!(s.st()["show_diff"] == true && s.setting("show_diff") == "1");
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
