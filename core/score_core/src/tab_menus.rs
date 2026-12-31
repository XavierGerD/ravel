//! What the ribbon's buttons and the toolbar's four menus (View, Score, Layout, Filter) go by and do
//! (was Score Editor.lua's
//! PV.score_items, view_items, layout_items, filter_items, ribbon_extras, ribbon_state, ribbon_act,
//! ribbon_do, tab_menu and on_button). ribbon.rs has the items, their labels and where they are; here
//! which are checked, greyed out or hidden now (`fill`), and the act each one does (`act_of`). What only
//! the script can do of it (REAPER's window, its dialogs and actions: OWN) is left to it: the act answers
//! `run`, its name.

use serde_json::{json, Map, Value};

use crate::actions::{text, Act};
use crate::desk::{Desk, Edits};
use crate::editor::SECTION;
use crate::formatting;
use crate::link;
use crate::{parts, project};
use crate::ribbon::{TABS, TRANSPORT};
use crate::track::tonumber;

/// the items the script does itself: Instrument setup (its first frame's mouse), the exports (the pages':
/// what it knows of the project's file told to export.rs), REAPER's shortcut dialog, the zoom about the window's middle, the window docked,
/// the manual opened in the browser; the transport's too
const OWN: [&str; 9] = ["setup", "import", "export", "export_parts", "shortcut", "zoom_in", "zoom_out", "dock", "manual"];
/// the user's settings turned here, on unless saved so or not: open at startup, the button in REAPER's
/// toolbar, slow frames logged (for diagnostics: in no menu)
const SETTINGS: [(&str, bool); 3] = [("autostart", true), ("toolbar_button", true), ("perf_log", false)];

fn setting(a: &Act, name: &str) -> Option<bool> { setting_on(a.h, name) }
/// a setting of SETTINGS, whether it's on (None: no such setting)
pub(crate) fn setting_on(h: &dyn score_host::Host, name: &str) -> Option<bool> {
    let on = SETTINGS.iter().find(|s| s.0 == name)?.1;
    Some(match h.setting_get(SECTION, name).as_deref() { Some("0") => false, Some("1") => true, _ => on })
}

/// the act an item does, with its facts (None: no such item)
pub(crate) fn act_of(item: &str) -> Option<Value> {
    let act = |a: &str| json!({ "act": a });
    let switch = |name: &str| json!({ "act": "switch", "name": name });
    let numbers = |mode: &str| json!({ "act": "bar_numbers", "mode": mode });
    Some(match item {
        "radial_menu" | "palette" | "follow" => switch(item),
        "diff" => switch("show_diff"),
        "settings" => act("settings"),
        "focus" | "go_to_bar" | "credits" | "transposed" | "numbers_height" | "infer_key"
        | "dictionary" | "humanize" | "quantize" | "make_system" | "make_page" | "page_setup" | "hide_staves" => act(item),
        "numbers_all" => numbers(""),
        "numbers_system" => numbers("system"),
        "numbers_none" => numbers("none"),
        "push" | "pull" => json!({ "act": item, "say": true }),      // (the selected notes, never the whole score at once)
        "optimize" => act("even"),
        "fit_page" => act("fit"),
        "clear_format" => act("clear"),
        "unhide_staves" => act("show_all_staves"),
        "select_all" => act("select_staves"),
        "select_page" | "select_system" | "select_instrument" => act(item),
        "close_lanes" => act("close_lanes"),
        "link" => act("link_menu"),
        _ if SETTINGS.iter().any(|s| s.0 == item) => json!({ "act": "setting", "name": item }),
        _ if OWN.contains(&item) || TRANSPORT.contains(&item) => json!({ "act": "own", "run": item }),
        _ => match item.split_once(':')? {
            ("show_staff", at) => {
                let mut n = at.split(':').map(|x| x.parse::<i64>().ok());
                let mut next = || n.next().flatten();
                json!({ "act": "show_staff", "line": next()?, "first": next()?, "last": next()? })
            }
            ("part", at) => json!({ "act": "show_part", "tracks": at.split(',').filter_map(|x| x.parse::<i64>().ok()).collect::<Vec<_>>() }),
            ("filter_by", kind) => json!({ "act": "filter", "filter": kind }),
            _ => return None,
        },
    })
}

/// the items' flags that are on, by item
#[derive(Default)]
struct Flags(Map<String, Value>);
impl Flags {
    fn set(&mut self, item: &str, flag: &str, on: bool) {
        if on { self.0.entry(item).or_insert_with(|| json!({}))[flag] = json!(true) }
    }
    fn checked(&mut self, item: &str, on: bool) { self.set(item, "checked", on) }
    fn grayed(&mut self, item: &str, on: bool) { self.set(item, "grayed", on) }
}

/// The items' state now as ribbon.rs takes it (State), those of these tabs, put with what `state` has
/// already; subs: the hidden staves' list too. given, what only the script knows: cmd (the editor's action
/// has its number), shortcut (the action's, as REAPER names it), dialog (REAPER can ask for one), button
/// (REAPER's toolbar can be given one: macOS's extension), app (Ravel's own: no action, no docker)
fn put_state(a: &Act, given: &Value, tabs: &[&str], subs: bool, state: &mut Value) {
    let told = |k: &str| given.get(k).is_some_and(|v| v == true);
    let kept = |k: &str| a.h.project_get_bytes(SECTION, k).unwrap_or_default();
    let mut f = Flags::default();
    let paged = a.ed.page && a.shown;
    // (the page's formatting, Focus on staves on: not read, so not changed; rebuild_opts.rs)
    let formats = paged && a.ed.focus.is_none();
    let mut listed = Map::new();
    for &tab in tabs {
        match tab {
            "view" => {
                f.checked("radial_menu", a.ed.radial_menu);
                f.checked("palette", a.ed.palette);
                f.checked("focus", a.ed.focus.is_some());
                f.grayed("go_to_bar", !a.shown);
                f.checked("follow", a.ed.follow);
                f.set("dock", "hidden", told("app"));
                if subs {
                    // (the score, and each instrument's part)
                    let part = !parts::shown(a.h).is_empty();
                    f.checked("part:", !part);
                    let mut list = vec![json!(["Score", "part:"])];
                    for (name, tracks) in parts::instruments(a.h).unwrap_or_default() {
                        let id = format!("part:{}", tracks.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(","));
                        f.checked(&id, part && parts::is(a.h, &tracks));
                        list.push(json!([name, id]));
                    }
                    listed.insert("part".into(), json!(list));
                }
            }
            "score" => {
                f.checked("transposed", kept("written") == b"1");
                let numbers = kept("bar_numbers");
                f.checked("numbers_system", numbers == b"system");
                f.checked("numbers_none", numbers == b"none");
                f.checked("numbers_all", numbers != b"system" && numbers != b"none");
                f.grayed("numbers_height", tonumber(&kept("bar_numbers_dy")).map_or(0.0, |n| n.f()) == 0.0);
                f.grayed("infer_key", !a.shown);
                for item in ["export", "export_parts"] { f.grayed(item, !(a.ed.page && a.pages.is_some())) }
            }
            "layout" => {
                for item in ["optimize", "fit_page"] { f.grayed(item, !(formats && a.pages.is_some())) }
                let bars = a.passage();
                match bars.as_ref().filter(|_| formats) {
                    Some(r) => {
                        state["bars"] = json!([r.m1, r.m2]);
                        f.checked("make_system", formatting::is_system(a.h, a.lay, r.m1, r.m2));
                        f.checked("make_page", formatting::is_page(a.h, a.lay, r.m1, r.m2));
                    }
                    None => for item in ["make_system", "make_page", "clear_format"] { f.grayed(item, true) },
                }
                f.grayed("hide_staves", !formats);
                // (the instruments the first selected bar's line hides now)
                let hidden = bars.filter(|_| formats).and_then(|r| formatting::hidden_at(a.lay, a.pages, r.m1)).filter(|(_, l)| !l.is_empty());
                f.set("show_staff", "hidden", hidden.is_none());
                if let Some((k, list)) = hidden.filter(|_| subs) {
                    listed.insert("show_staff".into(), json!(list.iter().map(|x| json!([x.name, format!("show_staff:{}:{}:{}", k + 1, x.first, x.last)])).collect::<Vec<_>>()));
                }
                f.checked("unhide_staves", a.ed.page && !project::hide_staves(a.h).is_empty());
                f.grayed("unhide_staves", !a.ed.page || a.ed.focus.is_some());
            }
            "filter" => {
                for item in ["select_all", "filter_by"] { f.grayed(item, !a.shown) }
                // (the bars selected: their pages and lines as laid out now, none in a scroll view)
                let bars = a.passage().is_some();
                f.grayed("select_instrument", !bars);
                for item in ["select_page", "select_system"] { f.grayed(item, !(bars && a.ed.page && a.pages.is_some())) }
            }
            "midi" => {
                f.checked("diff", a.ed.show_diff);
                for item in ["push", "pull", "humanize", "quantize"] { f.grayed(item, !a.shown) }
                f.grayed("close_lanes", !a.shown || a.lay.lanes.iter().all(Option::is_none));
            }
            _ => {}
        }
    }
    if !listed.is_empty() { state["subs"] = Value::Object(listed) }
    state["items"] = Value::Object(f.0);
    // (the keys the menus name, the user's where they gave others)
    if !a.ed.keys.is_empty() {
        let keys: Map<String, Value> = crate::ribbon::ITEMS.iter().filter(|i| i.shortcut)
            .filter_map(|i| Some((i.id.to_owned(), json!(a.ed.keys.keys_of(i.id)?)))).collect();
        state["keys"] = Value::Object(keys);
    }
}

fn all_tabs() -> Vec<&'static str> { TABS.iter().map(|t| t.0).collect() }

/// The items' state put in a ribbon's (ribbon_view.rs's frame; given: what only the script knows of them): those
/// of the tab shown; a press, every tab's (a right-click opens any tab's menu). And its first row's: the
/// transport's, the Link mode
pub fn fill(desk: &mut dyn Desk, state: &mut Value, given: &Value, press: bool) {
    let a = desk.act();
    let tabs = if press { all_tabs() } else { vec![a.ed.ribbon_tab.as_str()] };
    put_state(&a, given, &tabs, press, state);
    if !state["row"].is_object() { state["row"] = json!({}) }
    let row = &mut state["row"];
    row["play"] = json!(a.h.play_state().unwrap_or(0));
    row["link"] = json!(link::mode_of(a.h).name());
}

impl Edits<'_> {
    /// these acts by their names (None: another's): switch (name: one of the editor's, editor.rs's SWITCHES)
    /// and setting (name: SETTINGS), turned and saved as the user's; own (run, on), the script's. The answer:
    /// run, what the script does now, and on, how it's turned (or what it's done on, or was typed for it)
    pub(crate) fn tab_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        let name = text(op, "name").unwrap_or("");
        let a = self.desk.act();
        let (run, on) = match act {
            "switch" => match a.ed.switch(a.h, name) { Ok(on) => ((name == "palette").then_some(name), Some(json!(on))), Err(e) => return Some(Err(e)) },
            "setting" => {
                let Some(was) = setting(&a, name) else { return Some(Err(format!("act: no setting {name:?}"))) };
                a.h.setting_set(SECTION, name, if was { "0" } else { "1" });
                ((name != "autostart").then_some(name), Some(json!(!was)))
            }
            "own" => (text(op, "run"), op.get("on").or(op.get("typed")).cloned()),
            _ => return None,
        };
        if let Some(run) = run { self.answer.insert("run".into(), json!(run)); }
        if let Some(on) = on { self.answer.insert("on".into(), on); }
        Some(Ok(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ribbon::{Kind, FILTERS, ITEMS};

    #[test]
    fn every_item_does_something() {
        for i in ITEMS.iter().filter(|i| i.kind != Kind::Sub) { assert!(act_of(i.id).is_some(), "{}", i.id) }
        for t in TRANSPORT { assert_eq!(act_of(t), Some(json!({ "act": "own", "run": t }))) }
        for (k, _) in FILTERS { assert_eq!(act_of(&format!("filter_by:{k}")), Some(json!({ "act": "filter", "filter": k }))) }
        assert_eq!(act_of("select_all"), Some(json!({ "act": "select_staves" })), "the whole score: every staff's every bar");
        for id in ["select_page", "select_system", "select_instrument"] { assert_eq!(act_of(id), Some(json!({ "act": id }))) }
        assert_eq!(act_of("quantize"), Some(json!({ "act": "quantize" })));
        assert_eq!(act_of("show_staff:2:3:4"), Some(json!({ "act": "show_staff", "line": 2, "first": 3, "last": 4 })));
        for no in ["show_staff:2:3", "nope", "nope:1", "show_staff", "view", "quantize:auto"] { assert_eq!(act_of(no), None, "{no}") }
    }

    #[test]
    fn flags_only_when_on() {
        let mut f = Flags::default();
        f.checked("a", false);
        f.checked("b", true);
        f.grayed("b", true);
        assert_eq!(Value::Object(f.0), json!({ "b": { "checked": true, "grayed": true } }));
    }
}
