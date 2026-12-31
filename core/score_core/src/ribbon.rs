//! The ribbon toolbar: its items, the tabs they sit on, and the four menus (View,
//! Score, Layout, Filter) built from them. tab_menus.rs says each item's state (checked, greyed out,
//! hidden, the selected bars, the open/close shortcut, the hidden staves) and does what each does; the
//! labels, the order and the menus' text are this file's. Ported from Score Editor.lua's menus.

use serde_json::{json, Map, Value};

use crate::menus::Item as Entry;
use crate::tab_menus::act_of;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// runs something
    Action,
    /// on or off (shown checked)
    Toggle,
    /// opens a list of its own
    Sub,
}

#[derive(Clone, Copy, Debug)]
pub struct Item {
    /// what it's known by (tab_menus.rs: what it does)
    pub id: &'static str,
    /// the label in the menus (the selection may add to it: `label`)
    pub label: &'static str,
    /// whether its shortcut (shortcuts.rs's, of its id) is shown after a tab in the menus, and in the ribbon's hint
    pub shortcut: bool,
    /// the ribbon button's label
    pub short: &'static str,
    pub kind: Kind,
    /// where the ribbon shows it: its tab and its group on that tab
    pub tab: &'static str,
    pub group: &'static str,
    /// its icon: a Lucide name (ICONS)
    pub icon: &'static str,
}

const fn it(id: &'static str, label: &'static str, short: &'static str, kind: Kind, tab: &'static str,
            group: &'static str, icon: &'static str) -> Item {
    Item { id, label, shortcut: false, short, kind, tab, group, icon }
}
const fn key(mut i: Item) -> Item { i.shortcut = true; i }

use Kind::*;

/// every item, the menus' and the ribbon's (the ribbon's order: by tab, then group, as listed)
pub const ITEMS: &[Item] = &[
    // View
    it("palette", "Show note palette", "Palette", Toggle, "view", "Display", "grid-3x2"),
    key(it("focus", "Focus on staves", "Focus", Toggle, "view", "Display", "focus")),
    it("part", "Score or part", "Part", Sub, "view", "Display", "file-music"),
    it("radial_menu", "Radial note menu on right-click", "Radial menu", Toggle, "view", "Display", "chart-pie"),
    it("zoom_out", "Zoom out", "Zoom out", Action, "view", "View", "zoom-out"),
    it("zoom_in", "Zoom in", "Zoom in", Action, "view", "View", "zoom-in"),
    it("follow", "Follow playback", "Follow", Toggle, "view", "View", "move-right"),
    it("dock", "Dock", "Dock", Action, "view", "View", "panel-bottom"),
    key(it("go_to_bar", "Go to bar...", "Go to bar", Action, "view", "Navigate", "arrow-right-to-line")),
    it("settings", "Settings...", "Settings", Action, "view", "Editor", "settings"),
    it("manual", "Manual (in your browser)", "Manual", Action, "view", "Help", "circle-help"),
    // Score
    it("credits", "Title, subtitle, composer, lyricist...", "Title", Action, "score", "Info", "type"),
    it("setup", "Instrument setup...", "Instruments", Action, "score", "Info", "piano"),
    it("dictionary", "Technique and marking dictionary...", "Dictionary", Action, "score", "Info", "book-open-text"),
    it("transposed", "Transposed score", "Transposed", Toggle, "score", "Notation", "replace"),
    it("bar_numbers", "Bar numbers", "Bar numbers", Sub, "score", "Notation", "list-ordered"),
    it("infer_key", "Infer key from notes", "Infer key", Action, "score", "Notation", "wand-sparkles"),
    it("import", "Import MusicXML...", "Import", Action, "score", "Output", "file-input"),
    it("export", "Export...", "Export", Action, "score", "Output", "file-output"),
    it("export_parts", "Export every part...", "Parts", Action, "score", "Output", "files"),
    // Layout
    it("optimize", "Even layout", "Even", Action, "layout", "Page", "align-vertical-space-around"),
    it("fit_page", "Fit to page", "Fit", Action, "layout", "Page", "shrink"),
    it("make_system", "Make into system", "System", Toggle, "layout", "Page", "wrap-text"),
    it("make_page", "Make into page", "Page", Toggle, "layout", "Page", "separator-horizontal"),
    it("clear_format", "Clear formatting", "Clear", Action, "layout", "Page", "eraser"),
    it("page_setup", "Page setup...", "Page setup", Action, "layout", "Page", "file-cog"),
    it("hide_staves", "Hide empty staves", "Hide empty", Action, "layout", "Staves", "eye-off"),
    it("show_staff", "Show a hidden staff", "Show staff", Sub, "layout", "Staves", "eye"),
    it("unhide_staves", "Unhide staves", "Unhide all", Toggle, "layout", "Staves", "list-plus"),
    // Filter
    key(it("select_all", "Select all", "Select all", Action, "filter", "Select", "square-dashed")),
    key(it("select_page", "Select the entire page", "Page", Action, "filter", "Select", "file-text")),
    key(it("select_system", "Select the entire system", "System", Action, "filter", "Select", "stretch-horizontal")),
    key(it("select_instrument", "Select every bar of the instrument", "Instrument", Action, "filter", "Select", "rectangle-horizontal")),
    it("filter_by", "Filter by", "Filter by", Sub, "filter", "Filter", "funnel"),
    // MIDI (while this tab is shown, each instrument's name, with a + before it, opens its lane: over.rs, under.rs)
    it("diff", "Differences", "Differences", Toggle, "midi", "MIDI", "diff"),
    it("push", "Push to MIDI", "Push", Action, "midi", "MIDI", "upload"),
    it("pull", "Pull from MIDI", "Pull", Action, "midi", "MIDI", "download"),
    it("humanize", "Humanize...", "Humanize", Action, "midi", "MIDI", "audio-waveform"),
    it("quantize", "Quantize score...", "Quantize", Action, "midi", "MIDI", "magnet"),
    it("close_lanes", "Close every MIDI lane", "Close all", Action, "midi", "Lanes", "eye-off"),
];

/// the icons' font (assets/fonts/lucide.ttf, lucide-static 1.60.0, ISC: Lucide-LICENSE.txt) and each
/// icon the ribbon uses, by its Lucide name: its character (the font's info.json; a new version of
/// the font may move them, so the table names its version)
pub const ICON_FONT: &str = "lucide";
pub const ICONS: &[(&str, char)] = &[
    ("align-vertical-space-around", '\u{e27a}'),
    ("arrow-right-to-line", '\u{e459}'),
    ("audio-waveform", '\u{e55b}'),
    ("book-open-text", '\u{e54a}'),
    ("chart-pie", '\u{e06b}'),
    ("circle-help", '\u{e082}'),
    ("diff", '\u{e30c}'),
    ("download", '\u{e0b2}'),
    ("eraser", '\u{e28f}'),
    ("eye", '\u{e0ba}'),
    ("eye-off", '\u{e0bb}'),
    ("file", '\u{e0c0}'),
    ("file-cog", '\u{e316}'),
    ("file-input", '\u{e0c5}'),
    ("file-music", '\u{e55e}'),
    ("file-output", '\u{e0c8}'),
    ("file-text", '\u{e0cc}'),
    ("files", '\u{e0cf}'),
    ("focus", '\u{e29e}'),
    ("funnel", '\u{e0dc}'),
    ("grid-3x2", '\u{e66f}'),
    ("list-ordered", '\u{e1d1}'),
    ("list-plus", '\u{e23f}'),
    ("magnet", '\u{e2b5}'),
    ("move-right", '\u{e490}'),
    ("panel-bottom", '\u{e42c}'),
    ("piano", '\u{e561}'),
    ("rectangle-horizontal", '\u{e376}'),
    ("settings", '\u{e154}'),
    ("replace", '\u{e3db}'),
    ("separator-horizontal", '\u{e1c8}'),
    ("shrink", '\u{e220}'),
    ("square-dashed", '\u{e1cb}'),
    ("stretch-horizontal", '\u{e27c}'),
    ("type", '\u{e198}'),
    ("upload", '\u{e19e}'),
    ("wand-sparkles", '\u{e357}'),
    ("wrap-text", '\u{e248}'),
    ("zoom-in", '\u{e1b6}'),
    ("zoom-out", '\u{e1b7}'),
];
pub fn icon_char(name: &str) -> Option<char> { ICONS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c) }

/// the items drawn with a glyph of the music font (Leland) instead of their Lucide icon, which
/// stays for when the music font was not measured: Transposed a flat (the B-flat instruments),
/// Infer key a sharp (a key signature's)
pub const MUSIC_ICONS: &[(&str, &str)] = &[("transposed", "flat"), ("infer_key", "sharp")];
pub fn music_icon(id: &str) -> Option<&'static str> { MUSIC_ICONS.iter().find(|(i, _)| *i == id).map(|(_, g)| *g) }

pub const TABS: &[(&str, &str)] = &[("view", "View"), ("score", "Score"), ("layout", "Layout"), ("filter", "Filter"), ("midi", "MIDI")];

/// the kinds of marking Filter by selects (PV.FILTERS's keys and labels, in its order)
pub const FILTERS: &[(&str, &str)] = &[
    ("dynamics", "Dynamics"), ("hairpins", "Hairpins"), ("slurs", "Slurs"), ("articulations", "Articulations"),
    ("techniques", "Techniques and text"), ("pedal", "Pedal"), ("tempo", "Tempo marks"), ("ornaments", "Ornaments"),
];
/// ...the layout's kinds of marking each one is
pub fn filter_kinds(key: &str) -> &'static [&'static str] {
    match key {
        "dynamics" => &["dyn"],
        "hairpins" => &["pin"],
        "slurs" => &["slur"],
        "articulations" => &["artic"],
        "techniques" => &["text", "legato"],
        "pedal" => &["pedal"],
        "tempo" => &["tempo"],
        "ornaments" => &["orn"],
        _ => &[],
    }
}

/// the bar numbers' submenu: (id, label); None a separator
const BAR_NUMBERS: &[Option<(&str, &str)>] = &[
    Some(("numbers_all", "Every bar")), Some(("numbers_system", "At the start of each line (page mode)")),
    Some(("numbers_none", "Hidden")), None, Some(("numbers_height", "Back to their usual height")),
];

/// each menu's items in its order ("-": a separator)
const MENUS: &[(&str, &[&str])] = &[
    ("view", &["radial_menu", "palette", "focus", "part", "go_to_bar", "-",
               "settings", "-", "manual"]),
    ("score", &["credits", "setup", "transposed", "bar_numbers", "infer_key", "dictionary", "-", "import", "export", "export_parts"]),
    ("layout", &["optimize", "fit_page", "make_system", "make_page", "clear_format", "page_setup", "hide_staves", "show_staff"]),
    ("filter", &["select_all", "select_page", "select_system", "select_instrument", "-", "filter_by"]),
    ("midi", &["diff", "push", "pull", "humanize", "quantize", "-", "close_lanes"]),
];

pub fn item(id: &str) -> Option<&'static Item> { ITEMS.iter().find(|i| i.id == id) }

/// What the items' state is now (tab_menus.rs): { items = { id = { checked, grayed, hidden } }, bars = [b1,
/// b2] (the selected bars, 0-based, when Make into system and the like can act on them), subs = { show_staff = [[label, id], ...] }, keys = { id = its keys } (the user's,
/// bindings.rs's: an item left out has the table's) }. An item left out is shown, enabled and unchecked.
#[derive(Default, Debug)]
pub struct State {
    items: Map<String, Value>,
    bars: Option<(i64, i64)>,
    subs: Map<String, Value>,
    keys: Map<String, Value>,
}

fn obj(v: Option<&Value>) -> Map<String, Value> {
    match v { Some(Value::Object(m)) => m.clone(), _ => Map::new() }
}

impl State {
    pub fn from_json(v: &Value) -> State {
        let bars = v.get("bars").and_then(|b| Some((b.get(0)?.as_i64()?, b.get(1)?.as_i64()?)));
        State { items: obj(v.get("items")), bars, subs: obj(v.get("subs")), keys: obj(v.get("keys")) }
    }
    fn flag(&self, id: &str, name: &str) -> bool {
        self.items.get(id).and_then(|s| s.get(name)).and_then(Value::as_bool).unwrap_or(false)
    }
    pub fn checked(&self, id: &str) -> bool { self.flag(id, "checked") }
    pub fn grayed(&self, id: &str) -> bool { self.flag(id, "grayed") }
    pub fn hidden(&self, id: &str) -> bool {
        self.flag(id, "hidden")
    }
    /// what a submenu lists (Show a hidden staff's staves, the parts): (label, id)
    fn listed(&self, id: &str) -> Vec<(String, String)> {
        let Some(Value::Array(list)) = self.subs.get(id) else { return Vec::new() };
        list.iter().filter_map(|e| Some((e.get(0)?.as_str()?.to_owned(), e.get(1)?.as_str()?.to_owned()))).collect()
    }
}

pub fn bars_label(m1: i64, m2: i64) -> String {
    if m1 == m2 { format!("bar {}", m1 + 1) } else { format!("bars {}-{}", m1 + 1, m2 + 1) }
}

/// an item's label as the menus show it now: with the selected bars, its key
pub fn label(i: &Item, s: &State) -> String {
    let base = match (i.id, s.bars) {
        ("make_system", Some((a, b))) => format!("Make into system ({})", bars_label(a, b)),
        ("make_page", Some((a, b))) => format!("Make into page ({})", bars_label(a, b)),
        ("clear_format", Some((a, b))) => format!("Clear formatting ({})", bars_label(a, b)),
        _ => i.label.to_owned(),
    };
    let keys = s.keys.get(i.id).and_then(Value::as_str).or_else(|| crate::shortcuts::keys_of(i.id));
    match keys.filter(|_| i.shortcut) { Some(k) => format!("{base}\t{k}"), None => base }
}

fn leaf(id: &str, label: impl Into<String>, s: &State) -> Entry {
    let does = act_of(id).unwrap_or_default();
    Entry { label: label.into(), checked: s.checked(id), grayed: s.grayed(id), does: crate::menus::Does::Act(does) }
}

/// a submenu's entries
pub fn sub_entries(id: &str, s: &State) -> Vec<Entry> {
    match id {
        "bar_numbers" => BAR_NUMBERS.iter().map(|e| match e {
            Some((id, label)) => leaf(id, *label, s),
            None => Entry::line(),
        }).collect(),
        "show_staff" | "part" => s.listed(id).into_iter().map(|(label, id)| leaf(&id, label, s)).collect(),
        "filter_by" => FILTERS.iter().map(|(k, label)| leaf(&format!("filter_by:{k}"), *label, s)).collect(),
        _ => Vec::new(),
    }
}

/// a tab's menu, its hidden items left out
pub fn menu(tab: &str, s: &State) -> Option<Vec<Entry>> {
    let (_, ids) = MENUS.iter().find(|(t, _)| *t == tab)?;
    // (no line at the end, when what's under it is hidden, nor two together, when what's between them is)
    let last = ids.iter().rposition(|id| *id != "-" && !s.hidden(id))?;
    let (mut out, mut lined) = (vec![], true);
    for id in &ids[..=last] {
        if *id == "-" {
            if !lined { out.push(Entry::line()) }
            lined = true;
            continue;
        }
        let Some(i) = item(id) else { continue };
        if s.hidden(id) { continue }
        out.push(match i.kind {
            Sub => Entry::sub(label(i, s), sub_entries(id, s)),
            _ => leaf(id, label(i, s), s),
        });
        lined = false;
    }
    Some(out)
}

// ---- the ribbon itself: the tab row and the active tab's buttons, laid out, drawn and clicked ----

/// the transport's buttons (PV.TRANSPORT's ids, in its order)
pub const TRANSPORT: &[&str] = &["t_start", "t_play", "t_pause", "t_stop", "t_end"];

/// the Link mode's label and its dot's colour (PV.LINK_LABELS, PV.LINK_DOTS)
fn link_look(mode: &str) -> (&'static str, &'static str) {
    match mode {
        "push" => ("Link: Push", "yellow"),
        "pull" => ("Link: Pull", "yellow"),
        "bi" => ("Link: Bidirectional", "red"),
        _ => ("Link: Off", "accent_300"),
    }
}

/// What the ribbon is given each frame, besides the items' State: the window's width, its pixels
/// per point, the tab shown, the mouse and what it did, and the tab row's own state.
#[derive(Debug, Default)]
pub struct Frame {
    pub w: f64,
    pub scale: f64,
    pub tab: String,
    pub mx: f64,
    pub my: f64,
    /// "left", "right" or none: a press this frame
    pub click: Option<String>,
    pub play: i64,
    pub link: String,
    pub docked: bool,
    /// a warning shown at the row's end (instruments whose markings aren't played)
    pub warn: Option<String>,
    /// the version running, shown small at the row's right end (none: the tests, a host that gave none)
    pub version: Option<String>,
    /// whether the icons' font is there (else each icon is an empty box)
    pub icons: bool,
    /// whether the music font is there (else the Lucide icons of MUSIC_ICONS' items)
    pub music: bool,
}

impl Frame {
    pub fn from_json(v: &Value) -> Frame {
        let n = |k: &str| v.get(k).and_then(Value::as_f64);
        let row = v.get("row").cloned().unwrap_or(Value::Null);
        let r = |k: &str| row.get(k).and_then(Value::as_i64).unwrap_or(0);
        let mut f = Frame {
            w: n("w").unwrap_or(800.0), scale: n("scale").filter(|s| *s > 0.0).unwrap_or(1.0),
            mx: v.get("mouse").and_then(|m| m.get("x")).and_then(Value::as_f64).unwrap_or(-1.0),
            my: v.get("mouse").and_then(|m| m.get("y")).and_then(Value::as_f64).unwrap_or(-1.0),
            click: v.get("mouse").and_then(|m| m.get("click")).and_then(Value::as_str).map(str::to_owned),
            play: r("play"),
            link: row.get("link").and_then(Value::as_str).unwrap_or("off").to_owned(),
            docked: row.get("docked").and_then(Value::as_bool).unwrap_or(false),
            warn: row.get("warn").and_then(Value::as_str).filter(|w| !w.is_empty()).map(str::to_owned),
            version: row.get("version").and_then(Value::as_str).filter(|v| !v.is_empty()).map(str::to_owned),
            icons: v.get("icons").and_then(Value::as_bool).unwrap_or(false),
            music: v.get("music").and_then(Value::as_bool).unwrap_or(false),
            ..Frame::default()
        };
        f.set_tab(v.get("tab").and_then(Value::as_str).unwrap_or("layout"));
        f
    }
    /// the tab shown (one there isn't: Layout)
    pub fn set_tab(&mut self, tab: &str) { self.tab = if TABS.iter().any(|(t, _)| *t == tab) { tab } else { "layout" }.to_owned() }
    fn px(&self, v: f64) -> f64 { (v * self.scale + 0.5).floor() }
}

/// sizes, in points (the tab row, the ribbon under it)
pub const TAB_H: f64 = 30.0;
pub const RIBBON_H: f64 = 64.0;

/// something clickable, where it is
#[derive(Debug, Clone, PartialEq)]
pub enum Hit { Tab(String), Item(String), Transport(String), Link, More }
impl Hit {
    /// its name (a tab's: "tab:<id>")
    pub fn id(&self) -> String {
        match self { Hit::Tab(t) => format!("tab:{t}"), Hit::Item(i) | Hit::Transport(i) => i.clone(), Hit::Link => "link".into(), Hit::More => "more".into() }
    }
}

#[derive(Debug, Clone)]
pub struct Boxed { pub hit: Hit, pub x: f64, pub y: f64, pub w: f64, pub h: f64, pub grayed: bool }
impl Boxed {
    fn has(&self, x: f64, y: f64) -> bool { x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h }
}

/// the ribbon laid out and drawn: its height, its shapes (paint.rs's),
/// what can be clicked, the hint, the items that didn't fit (the » list)
pub struct Bar { pub h: f64, pub draw: Vec<Value>, pub boxes: Vec<Boxed>, pub hint: String, pub more: Vec<&'static str>,
                 /// icons only (too narrow for the labels)
                 pub compact: bool }

struct Pen<'a> { out: Vec<Value>, fonts: &'a dyn crate::render::Fonts }
impl Pen<'_> {
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: &str) { self.out.push(json!(["rect", x, y, w, h, c])) }
    fn rrect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, c: &str, fill: bool) {
        self.out.push(json!(["rrect", x, y, w, h, r, c, fill]))
    }
    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, c: &str) { self.out.push(json!(["line", x1, y1, x2, y2, c])) }
    fn tri(&mut self, p: [f64; 6], c: &str) { self.out.push(json!(["tri", p[0], p[1], p[2], p[3], p[4], p[5], c])) }
    fn circle(&mut self, x: f64, y: f64, r: f64, c: &str) { self.out.push(json!(["circle", x, y, r, c])) }
    fn measure(&self, s: &str, size: f64) -> (f64, f64) { self.fonts.measure("Arial", size, false, false, s) }
    fn text(&mut self, x: f64, y: f64, s: &str, size: f64, c: &str) { self.out.push(json!(["text", x, y, s, size, c])) }
    /// one icon of the icons' font, centred on cx, cy
    fn icon(&mut self, cx: f64, cy: f64, ch: char, size: f64, c: &str) {
        let s = ch.to_string();
        let (w, h) = self.fonts.measure(ICON_FONT, size, false, false, &s);
        self.out.push(json!(["text", (cx - w / 2.0).floor(), (cy - h / 2.0).floor(), s, size, c, ICON_FONT]))
    }
    /// one music glyph centred on cx, cy, its ink about `size` high: ["glyph", x, baseline y,
    /// name, pixels per staff space, colour]
    fn glyph(&mut self, cx: f64, cy: f64, name: &str, size: f64, c: &str) {
        let g = crate::glyphs::glyph(name);
        let sp = size / 2.4;
        let x = (cx - (g.x0 + g.x1) / 2.0 * sp).floor();
        let base = (cy + (g.y0 + g.y1) / 2.0 * sp).floor();
        self.out.push(json!(["glyph", x, base, name, sp, c]))
    }
    /// a button's ground (chrome_button's): the accent when on, lighter when the mouse is over it
    fn chrome(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, on: bool, hover: bool) {
        self.rrect(x, y, w, h, r, if on { "accent_900" } else if hover { "neutral_900" } else { "surface" }, true);
        self.rrect(x, y, w, h, r, if on { "accent" } else { "divider" }, false);
    }
}

/// one button of the ribbon
fn button_label(i: &Item, f: &Frame) -> String {
    let base = if i.id == "dock" && f.docked { "Undock" } else { i.short };
    if i.kind == Sub { format!("{base} \u{25BC}") } else { base.to_owned() }
}

/// the ribbon at this frame (tab row, then the tab's groups of buttons)
pub fn bar(f: &Frame, s: &State, fonts: &dyn crate::render::Fonts) -> Bar {
    let p = |v: f64| f.px(v);
    let (tab_h, rib_h) = (p(TAB_H), p(RIBBON_H));
    let h = tab_h + rib_h;
    let mut pen = Pen { out: Vec::new(), fonts };
    let mut boxes: Vec<Boxed> = Vec::new();
    let over = |x: f64, y: f64, w: f64, hh: f64| f.mx >= x && f.mx < x + w && f.my >= y && f.my < y + hh;
    pen.rect(0.0, 0.0, f.w, h, "surface");
    pen.line(0.0, tab_h - 1.0, f.w, tab_h - 1.0, "divider");
    pen.line(0.0, h - 1.0, f.w, h - 1.0, "divider");

    // the tab row: the tabs, the transport, Link, the hint
    let (by, bh) = (p(4.0), tab_h - p(8.0));
    let mut x = p(6.0);
    let size14 = p(14.0);
    for (id, name) in TABS {
        let (tw, th) = pen.measure(name, size14);
        let w = tw + p(20.0);
        let on = *id == f.tab;
        let hov = over(x, by, w, bh);
        if hov && !on { pen.rrect(x, by, w, bh, p(4.0), "neutral_900", true) }
        pen.text(x + p(10.0), by + ((bh - th) / 2.0).floor(), name, size14, if on { "accent" } else { "neutral_300" });
        if on { pen.rect(x + p(6.0), tab_h - p(3.0), w - p(12.0), p(2.0), "accent") }
        boxes.push(Boxed { hit: Hit::Tab((*id).to_owned()), x, y: by, w, h: bh, grayed: false });
        x += w + p(2.0);
    }
    x += p(16.0);
    let tw = bh + p(4.0);
    for id in TRANSPORT {
        let on = (*id == "t_play" && f.play & 1 == 1 && f.play & 2 == 0) || (*id == "t_pause" && f.play & 2 == 2);
        pen.chrome(x, by, tw, bh, p(4.0), on, over(x, by, tw, bh));
        let c = if on { "accent" } else { "neutral_300" };
        let (cx, cy, r) = (x + tw / 2.0, by + bh / 2.0, (bh * 0.22).floor());
        let tri = |pen: &mut Pen, x1: f64, x2: f64| pen.tri([x1, cy - r, x1, cy + r, x2, cy], c);
        match *id {
            "t_play" => tri(&mut pen, cx - r * 0.8, cx + r),
            "t_pause" => { pen.rect(cx - r * 0.8, cy - r, r * 0.6, 2.0 * r + 1.0, c); pen.rect(cx + r * 0.2, cy - r, r * 0.6, 2.0 * r + 1.0, c) }
            "t_stop" => pen.rect(cx - r * 0.85, cy - r * 0.85, r * 1.7, r * 1.7, c),
            "t_start" => { pen.rect(cx - r, cy - r, p(2.0), 2.0 * r + 1.0, c); tri(&mut pen, cx + r, cx - r + p(2.0)) }
            _ => { tri(&mut pen, cx - r, cx + r - p(2.0)); pen.rect(cx + r - p(2.0), cy - r, p(2.0), 2.0 * r + 1.0, c) }
        }
        boxes.push(Boxed { hit: Hit::Transport((*id).to_owned()), x, y: by, w: tw, h: bh, grayed: false });
        x += tw + p(2.0);
    }
    x += p(10.0);
    let (label, dot) = link_look(&f.link);
    let r = p(5.0);
    let (lw, lh) = pen.measure(label, size14);
    let w = lw + p(16.0) + 2.0 * r + p(6.0);
    pen.chrome(x, by, w, bh, p(4.0), false, over(x, by, w, bh));
    pen.circle(x + p(8.0) + r, by + (bh / 2.0).floor(), r, dot);
    pen.text(x + p(8.0) + 2.0 * r + p(6.0), by + ((bh - lh) / 2.0).floor(), label, size14, "neutral_300");
    boxes.push(Boxed { hit: Hit::Link, x, y: by, w, h: bh, grayed: false });
    let hint_x = x + w + p(12.0);

    // (the version, small and dim, at the tab row's right end; the hint stops short of it)
    let size11 = p(11.0);
    let mut row_end = f.w - p(6.0);
    if let Some(v) = &f.version {
        let label = format!("v{}", v.trim_start_matches('v'));
        let (vw, vh) = pen.measure(&label, size11);
        let vx = (f.w - p(10.0) - vw).floor();
        if vx >= hint_x {
            pen.text(vx, ((tab_h - vh) / 2.0).floor(), &label, size11, "neutral_600");
            row_end = vx - p(12.0);
        }
    }

    // the ribbon: the tab's groups, left to right; what doesn't fit goes to the » list
    let size12 = p(12.0);
    // (the buttons, then each group's title under them with the same room above it as below)
    let title_h = pen.measure("Page", size11).1;
    let gap = p(4.0);
    let (iy, ih) = (tab_h + p(4.0), (rib_h - p(4.0) - 2.0 * gap - title_h).floor());
    let title_y = iy + ih + gap;
    let more_w = p(28.0);
    let mut x = p(6.0);
    let mut more: Vec<&'static str> = Vec::new();
    let mut groups: Vec<(&str, Vec<&'static Item>)> = Vec::new();
    for i in ITEMS.iter().filter(|i| i.tab == f.tab && !(s.hidden(i.id) && i.id != "show_staff")) {
        match groups.last_mut() { Some((g, list)) if *g == i.group => list.push(i), _ => groups.push((i.group, vec![i])) }
    }
    // too narrow for every button with its label: icons only (their labels in the hint), then the
    // » list for what still doesn't fit. Without the icons' font the labels stay.
    let isz = p(20.0);
    let full_w = |pen: &Pen, i: &Item| (pen.measure(&button_label(i, f), size12).0 + p(14.0)).max(p(44.0));
    let needed: f64 = p(6.0) + groups.iter().map(|(_, list)| list.iter().map(|i| full_w(&pen, i) + p(2.0)).sum::<f64>() + p(10.0)).sum::<f64>();
    let compact = f.icons && needed > f.w;
    let mut hover_hint = None;
    for (gi, (group, list)) in groups.iter().enumerate() {
        let gx = x;
        let mut hovered: Option<(f64, String)> = None;     // (icons only: the label of the button under the mouse)
        for i in list {
            let label = button_label(i, f);
            let (lw, lh) = pen.measure(&label, size12);
            let w = if compact { isz + p(14.0) } else { full_w(&pen, i) };
            let last = gi + 1 == groups.len() && std::ptr::eq(*i, *list.last().unwrap());
            if !more.is_empty() || x + w > f.w - if last { p(6.0) } else { more_w + p(10.0) } {
                more.push(i.id);
                continue;
            }
            let grayed = s.grayed(i.id) || (i.id == "show_staff" && s.hidden(i.id));
            let on = s.checked(i.id) || (i.id == "unhide_staves" && s.checked(i.id));
            let hov = !grayed && over(x, iy, w, ih);
            if hov || on { pen.chrome(x, iy, w, ih, p(4.0), on, hov) }
            let ink = if grayed { "neutral_700" } else if on { "accent" } else { "neutral_300" };
            // (the icon's box: empty without the icons' font; icons only: the icon in the middle)
            let icy = if compact { iy + ih / 2.0 } else { iy + p(4.0) + isz / 2.0 };
            match icon_char(i.icon).filter(|_| f.icons) {
                _ if f.music && music_icon(i.id).is_some() => pen.glyph(x + w / 2.0, icy, music_icon(i.id).unwrap(), isz, ink),
                Some(ch) => pen.icon(x + w / 2.0, icy, ch, isz, ink),
                None => pen.rrect(x + ((w - isz) / 2.0).floor(), iy + p(4.0), isz, isz, p(3.0), if grayed { "neutral_800" } else { "neutral_600" }, false),
            }
            if !compact { pen.text(x + ((w - lw) / 2.0).floor(), iy + ih - lh - p(4.0), &label, size12, ink) }
            if over(x, iy, w, ih) {
                hover_hint = Some(label_hint(i, s));
                if compact { hovered = Some((x + w / 2.0, label.clone())) }
            }
            boxes.push(Boxed { hit: Hit::Item(i.id.to_owned()), x, y: iy, w, h: ih, grayed });
            x += w + p(2.0);
        }
        if x > gx {
            let (gw, _) = pen.measure(group, size11);
            if let Some((cx, label)) = &hovered {               // (icons only: the hovered button's label in its title's place)
                let (lw, _) = pen.measure(label, size11);
                pen.text((cx - lw / 2.0).max(p(6.0)).min(f.w - lw - p(6.0)).floor(), title_y, label, size11, "neutral_300");
            } else if gw <= x - p(2.0) - gx || !compact {      // (icons only: a title wider than its group left out)
                pen.text(gx + ((x - p(2.0) - gx - gw) / 2.0).max(0.0).floor(), title_y, group, size11, "neutral_500");
            }
            x += p(6.0);
            if gi + 1 < groups.len() && more.is_empty() { pen.line(x - p(4.0), tab_h + p(6.0), x - p(4.0), h - p(6.0), "divider") }
            x += p(4.0);
        }
    }
    if !more.is_empty() {
        let mx = f.w - more_w - p(6.0);
        pen.chrome(mx, iy, more_w, ih, p(4.0), false, over(mx, iy, more_w, ih));
        let (w, th) = pen.measure("\u{00BB}", p(16.0));
        pen.text(mx + ((more_w - w) / 2.0).floor(), iy + ((ih - th) / 2.0).floor(), "\u{00BB}", p(16.0), "neutral_300");
        boxes.push(Boxed { hit: Hit::More, x: mx, y: iy, w: more_w, h: ih, grayed: false });
    }
    // (the hint: an item's under the mouse, else the warning, in the Link mode's yellow, cut to
    // the room there is; else nothing)
    let size13 = p(13.0);
    let room = row_end - hint_x;
    let (hint, colour) = match (hover_hint, &f.warn) {
        (Some(h), _) => (h, "neutral_500"),
        (None, Some(w)) => {
            let mut chars: Vec<char> = w.chars().collect();
            let mut t = w.clone();
            while !chars.is_empty() && pen.measure(&t, size13).0 > room {
                chars.pop();
                t = format!("{}\u{2026}", chars.iter().collect::<String>().trim_end());
            }
            if chars.is_empty() { t.clear(); }
            (t, "yellow")
        }
        (None, None) => (String::new(), "neutral_500"),
    };
    let (hw, hh) = pen.measure(&hint, size13);
    if !hint.is_empty() && hint_x + hw <= row_end { pen.text(hint_x, ((tab_h - hh) / 2.0).floor(), &hint, size13, colour) }
    Bar { h, draw: pen.out, boxes, hint, more, compact }
}

/// an item's full label and shortcut, as the hint shows it
fn label_hint(i: &Item, s: &State) -> String { label(i, s).replace('\t', "   ") }

/// what a press does: a tab shown, what a button does (its act), a menu opened with its corner at x, y (a
/// tab's right-clicked, a button's own list, the » one's)
#[derive(Debug, Clone, PartialEq)]
pub enum Press { Tab(String), Do(Value), Menu { x: f64, y: f64, items: Vec<Entry> } }

/// what the press at the mouse does (None: nothing there, greyed out)
pub fn press(f: &Frame, s: &State, b: &Bar) -> Option<Press> {
    let click = f.click.as_deref()?;
    let hit = b.boxes.iter().rev().find(|x| x.has(f.mx, f.my)).filter(|x| !x.grayed)?;
    let below = |items: Vec<Entry>| Some(Press::Menu { x: hit.x, y: hit.y + hit.h, items });
    match (&hit.hit, click) {
        (Hit::Tab(t), "right") => Some(Press::Menu { x: f.mx, y: f.my, items: menu(t, s)? }),
        (Hit::Tab(t), _) => Some(Press::Tab(t.clone())),
        (_, "right") => None,
        (Hit::Transport(id), _) => act_of(id).map(Press::Do),
        (Hit::Link, _) => act_of("link").map(Press::Do),
        (Hit::Item(id), _) => match item(id) {
            Some(i) if i.kind == Sub => below(sub_entries(id, s)),
            _ => act_of(id).map(Press::Do),
        },
        // (a submenu of nothing left out: no staff hidden)
        (Hit::More, _) => below(b.more.iter().filter_map(|id| item(id)).filter(|i| i.kind != Sub || !sub_entries(i.id, s).is_empty()).map(|i| match i.kind {
            Sub => Entry::sub(label(i, s), sub_entries(i.id, s)),
            _ => leaf(i.id, if i.id == "dock" && f.docked { "Undock".to_owned() } else { label(i, s) }, s),
        }).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menus::shown;

    fn st(v: Value) -> State { State::from_json(&v) }

    use crate::render::{Fonts, MockFonts};

    fn frame(v: Value) -> (Frame, State) { (Frame::from_json(&v), State::from_json(&v)) }

    #[test]
    fn an_items_shortcut_is_the_tables() {
        for i in ITEMS.iter().filter(|i| i.shortcut) {
            assert!(crate::shortcuts::keys_of(i.id).is_some(), "{}: no shortcut of that id in shortcuts.rs", i.id);
        }
    }

    #[test]
    fn bar_lays_out_the_tab_and_its_groups() {
        let (f, s) = frame(json!({ "w": 1400, "scale": 1, "tab": "layout",
                                   "items": { "show_staff": { "hidden": true } } }));
        let b = bar(&f, &s, &MockFonts);
        assert_eq!(b.h, TAB_H + RIBBON_H);
        let items: Vec<_> = b.boxes.iter().filter_map(|x| match &x.hit { Hit::Item(i) => Some(i.as_str()), _ => None }).collect();
        assert_eq!(items, ["optimize", "fit_page", "make_system", "make_page", "clear_format", "page_setup", "hide_staves",
                           "show_staff", "unhide_staves"]);
        assert!(b.more.is_empty());
        assert_eq!(b.boxes.iter().filter(|x| matches!(x.hit, Hit::Tab(_))).count(), TABS.len());
        assert_eq!(b.hint, "", "nothing under the mouse, no warning: no hint");
        // a warning, cut to the room there is
        let (f, s2) = frame(json!({ "w": 1400, "scale": 1, "tab": "layout", "row": { "warn": "No MIDI profile: Flute" } }));
        assert_eq!(bar(&f, &s2, &MockFonts).hint, "No MIDI profile: Flute");
        let long = format!("No MIDI profile: {}", "Flute, ".repeat(60));
        let (f, s2) = frame(json!({ "w": 1400, "scale": 1, "tab": "layout", "row": { "warn": long } }));
        let h = bar(&f, &s2, &MockFonts).hint;
        assert!(h.starts_with("No MIDI profile: Flute") && h.ends_with('\u{2026}') && h.len() < long.len(), "{h}");
        // (show a hidden staff: there, greyed out, when no staff is hidden)
        assert!(b.boxes.iter().any(|x| x.hit == Hit::Item("show_staff".into()) && x.grayed));
    }

    #[test]
    fn the_version_at_the_top_right() {
        let version = |b: &Bar| b.draw.iter().find(|o| o[0] == "text" && o[3] == "v0.1.1").cloned();
        let (f, s) = frame(json!({ "w": 1400, "scale": 1, "tab": "layout", "row": { "version": "0.1.1" } }));
        let v = version(&bar(&f, &s, &MockFonts)).expect("the version drawn");
        let (vw, _) = MockFonts.measure("Arial", 11.0, false, false, "v0.1.1");
        assert_eq!(v[1].as_f64().unwrap(), (1400.0 - 10.0 - vw).floor(), "at the row's right end");
        assert!(v[2].as_f64().unwrap() < TAB_H, "in the tab row");
        // (none given, as in the tests: nothing; no room for it past the Link button: left out)
        let (f, s) = frame(json!({ "w": 1400, "scale": 1, "tab": "layout" }));
        assert!(version(&bar(&f, &s, &MockFonts)).is_none());
        let (f, s) = frame(json!({ "w": 300, "scale": 1, "tab": "layout", "row": { "version": "0.1.1" } }));
        assert!(version(&bar(&f, &s, &MockFonts)).is_none());
        // (a long warning stops short of it)
        let long = format!("No MIDI profile: {}", "Flute, ".repeat(60));
        let (f, s) = frame(json!({ "w": 1400, "scale": 1, "tab": "layout", "row": { "warn": long, "version": "0.1.1" } }));
        let b = bar(&f, &s, &MockFonts);
        let hint = b.draw.iter().find(|o| o[0] == "text" && o[3] == b.hint.as_str()).expect("the warning drawn");
        let (hw, _) = MockFonts.measure("Arial", 13.0, false, false, &b.hint);
        assert!(hint[1].as_f64().unwrap() + hw <= version(&b).unwrap()[1].as_f64().unwrap());
    }

    #[test]
    fn narrower_windows_show_icons_only_first() {
        let layout = |w: f64, icons: bool| { let (f, s) = frame(json!({ "w": w, "tab": "view", "icons": icons })); bar(&f, &s, &MockFonts) };
        let wide = layout(1400.0, true);
        assert!(!wide.compact && wide.more.is_empty());
        let mid = layout(700.0, true);
        assert!(mid.compact && mid.more.is_empty(), "{:?}", mid.more);
        assert!(!mid.draw.iter().any(|o| o[0] == "text" && o[3] == "Zoom out"));
        let no_font = layout(700.0, false);
        assert!(!no_font.compact && !no_font.more.is_empty());
        let b = mid.boxes.iter().find(|x| x.hit == Hit::Item("zoom_out".into())).unwrap().clone();
        let (f, s) = frame(json!({ "w": 700, "tab": "view", "icons": true, "mouse": { "x": b.x + 2.0, "y": b.y + 2.0 } }));
        assert!(bar(&f, &s, &MockFonts).draw.iter().any(|o| o[0] == "text" && o[3] == "Zoom out"));
        let narrow = layout(300.0, true);
        assert!(narrow.compact && !narrow.more.is_empty());
    }

    #[test]
    fn narrow_windows_put_the_rest_in_more() {
        let (f, s) = frame(json!({ "w": 400, "tab": "view" }));
        let b = bar(&f, &s, &MockFonts);
        assert!(!b.more.is_empty());
        assert!(b.boxes.iter().any(|x| x.hit == Hit::More));
        let last = b.boxes.iter().filter(|x| matches!(x.hit, Hit::Item(_) | Hit::More)).map(|x| x.x + x.w).fold(0.0, f64::max);
        assert!(last <= 400.0);
        let m = b.boxes.iter().find(|x| x.hit == Hit::More).unwrap().clone();
        let (f2, s2) = frame(json!({ "w": 400, "tab": "view", "mouse": { "x": m.x + 2.0, "y": m.y + 2.0, "click": "left" } }));
        let Some(Press::Menu { items, .. }) = press(&f2, &s2, &bar(&f2, &s2, &MockFonts)) else { panic!("no menu") };
        assert!(shown(&items).0.contains("Dock"), "{}", shown(&items).0);
    }

    #[test]
    fn clicks() {
        let (f, s) = frame(json!({ "w": 1400, "tab": "score" }));
        let b = bar(&f, &s, &MockFonts);
        let at = |hit: Hit| { let x = b.boxes.iter().find(|x| x.hit == hit).unwrap(); (x.x + 3.0, x.y + 3.0) };
        let act = |v: Value| Some(Press::Do(v));
        let press = |p: (f64, f64), click: &str, items: Value| {
            let v = json!({ "w": 1400, "tab": "score", "items": items, "mouse": { "x": p.0, "y": p.1, "click": click } });
            let (f, s) = frame(v);
            super::press(&f, &s, &bar(&f, &s, &MockFonts))
        };
        assert_eq!(press(at(Hit::Tab("view".into())), "left", json!({})), Some(Press::Tab("view".into())));
        let p = at(Hit::Tab("view".into()));
        let Some(Press::Menu { x, y, items }) = press(p, "right", json!({})) else { panic!("no menu") };
        assert!((x, y) == p && shown(&items).0.starts_with("Radial note menu"));
        assert_eq!(press(at(Hit::Item("transposed".into())), "left", json!({})), act(json!({ "act": "transposed" })));
        assert_eq!(press(at(Hit::Item("transposed".into())), "right", json!({})), None);
        assert_eq!(press(at(Hit::Item("infer_key".into())), "left", json!({ "infer_key": { "grayed": true } })), None);
        assert_eq!(press(at(Hit::Transport("t_play".into())), "left", json!({})), act(json!({ "act": "own", "run": "t_play" })));
        assert_eq!(press(at(Hit::Link), "left", json!({})), act(json!({ "act": "link_menu" })));
        let sub = press(at(Hit::Item("bar_numbers".into())), "left", json!({ "numbers_all": { "checked": true } }));
        let Some(Press::Menu { items, .. }) = sub else { panic!("no list") };
        assert!(shown(&items).0.starts_with("!Every bar|"));
        assert_eq!(press((5.0, 200.0), "left", json!({})), None);
    }

    #[test]
    fn ids_are_unique_and_menus_name_items() {
        let mut ids: Vec<_> = ITEMS.iter().map(|i| i.id).collect();
        ids.sort();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n);
        for (tab, list) in MENUS {
            assert!(TABS.iter().any(|(t, _)| t == tab));
            for id in *list { assert!(*id == "-" || item(id).map(|i| i.tab) == Some(*tab), "{id} on {tab}"); }
        }
    }

    #[test]
    fn every_item_has_its_icon() {
        for i in ITEMS { assert!(icon_char(i.icon).is_some(), "{}: {}", i.id, i.icon) }
        let (f, s) = frame(json!({ "w": 1400, "tab": "view", "icons": true }));
        let b = bar(&f, &s, &MockFonts);
        let icons = b.draw.iter().filter(|o| o.get(6).and_then(Value::as_str) == Some(ICON_FONT)).count();
        assert_eq!(icons, ITEMS.iter().filter(|i| i.tab == "view").count());
        let (f, s) = frame(json!({ "w": 1400, "tab": "view" }));
        assert!(!bar(&f, &s, &MockFonts).draw.iter().any(|o| o.get(6).and_then(Value::as_str) == Some(ICON_FONT)));
    }

    #[test]
    fn music_icons() {
        for (id, g) in MUSIC_ICONS { assert!(item(id).is_some(), "{id}"); assert!(crate::glyphs::glyph(g).cp != 0, "{g}") }
        let glyphs = |music: bool, icons: bool| {
            let (f, s) = frame(json!({ "w": 1400, "tab": "score", "icons": icons, "music": music }));
            bar(&f, &s, &MockFonts).draw.into_iter().filter(|o| o[0] == "glyph").collect::<Vec<_>>()
        };
        let g = glyphs(true, true);
        assert_eq!(g.iter().map(|o| o[3].as_str().unwrap()).collect::<Vec<_>>(), ["flat", "sharp"]);
        assert!(g.iter().all(|o| o[4].as_f64().unwrap() > 4.0));
        assert_eq!(glyphs(true, false).len(), 2);               // (a music glyph needs no icons' font)
        assert!(glyphs(false, true).is_empty());
        let (f, s) = frame(json!({ "w": 1400, "tab": "score", "icons": true }));
        let lucide = bar(&f, &s, &MockFonts).draw.iter().filter(|o| o.get(6).and_then(Value::as_str) == Some(ICON_FONT)).count();
        assert_eq!(lucide, ITEMS.iter().filter(|i| i.tab == "score").count());
    }

    #[test]
    fn view_menu_text() {
        let s = st(json!({ "items": { "palette": { "checked": true }, "go_to_bar": { "grayed": true } } }));
        let (text, acts) = shown(&menu("view", &s).unwrap());
        assert_eq!(text, "Radial note menu on right-click|!Show note palette|Focus on staves\tCtrl+F|>Score or part|\
                          #Go to bar...\tCtrl+G||Settings...||Manual (in your browser)");
        assert_eq!(acts.len(), 6);
        assert_eq!(acts[4], json!({ "act": "settings" }));
        assert_eq!(acts[5], json!({ "act": "own", "run": "manual" }));
        assert_eq!(acts[1], json!({ "act": "switch", "name": "palette" }));
    }

    #[test]
    fn submenus_close_on_their_last_item() {
        let s = st(json!({ "items": { "numbers_none": { "checked": true }, "numbers_height": { "grayed": true } } }));
        let (text, acts) = shown(&menu("score", &s).unwrap());
        assert!(text.contains("|>Bar numbers|Every bar|At the start of each line (page mode)|!Hidden||#<Back to their usual height|"));
        assert_eq!(acts[5], json!({ "act": "bar_numbers", "mode": "none" }));
    }

    #[test]
    fn layout_labels_follow_the_bars() {
        let s = st(json!({ "bars": [2, 4], "items": { "make_system": { "checked": true }, "show_staff": { "hidden": true } } }));
        let (text, _) = shown(&menu("layout", &s).unwrap());
        assert!(text.contains("|!Make into system (bars 3-5)|Make into page (bars 3-5)|Clear formatting (bars 3-5)|"));
        assert!(!text.contains("Show a hidden staff"));
        let s = st(json!({ "bars": [0, 0], "subs": { "show_staff": [["Flute", "show_staff:1:2:2"]] } }));
        let (text, acts) = shown(&menu("layout", &s).unwrap());
        assert!(text.contains("Make into page (bar 1)"));
        let lined = st(json!({ "items": { "settings": { "hidden": true } } }));
        assert!(shown(&menu("view", &lined).unwrap()).0.ends_with("|Go to bar...\tCtrl+G||Manual (in your browser)"), "one line, not two");
        let none = st(json!({ "items": { "manual": { "hidden": true } } }));
        assert_eq!(menu("view", &none).unwrap().last().unwrap().label, "Settings...", "no line at the end");
        // (the user's keys, where they gave an item's others)
        let mine = st(json!({ "keys": { "focus": "Ctrl+Shift+F" } }));
        assert!(shown(&menu("view", &mine).unwrap()).0.contains("|Focus on staves\tCtrl+Shift+F|"));
        assert!(text.ends_with("|>Show a hidden staff|<Flute"));
        // (the » list of a narrow window: left out with no staff hidden)
        for (listed, there) in [(json!([]), false), (json!([["Flute", "show:1"]]), true)] {
            let mut b = bar(&Frame::from_json(&json!({ "w": 300, "tab": "layout" })), &st(json!({})), &MockFonts);
            assert!(b.more.contains(&"show_staff"));
            b.boxes.retain(|x| x.hit == Hit::More);
            let m = b.boxes[0].clone();
            let f = Frame::from_json(&json!({ "w": 300, "tab": "layout", "mouse": { "x": m.x + 1.0, "y": m.y + 1.0, "click": "left" } }));
            let Some(Press::Menu { items, .. }) = press(&f, &st(json!({ "subs": { "show_staff": listed } })), &b) else { panic!("the list") };
            assert_eq!(shown(&items).0.contains("Show a hidden staff"), there);
        }
        assert_eq!(*acts.last().unwrap(), json!({ "act": "show_staff", "line": 1, "first": 2, "last": 2 }));
    }

    #[test]
    fn filter_menu_ids() {
        let (text, acts) = shown(&menu("filter", &st(json!({ "items": [] }))).unwrap());
        assert!(text.starts_with("Select all\tCtrl+A|Select the entire page\tCtrl+Alt+A|Select the entire system\tCtrl+Shift+A|\
                                    Select every bar of the instrument\tCtrl+Alt+Shift+A||>Filter by|Dynamics|"), "{text}");
        assert_eq!(acts.len(), 4 + FILTERS.len());
        assert_eq!(acts[..4], [json!({ "act": "select_staves" }), json!({ "act": "select_page" }), json!({ "act": "select_system" }), json!({ "act": "select_instrument" })]);
        assert_eq!(acts[4], json!({ "act": "filter", "filter": "dynamics" }));
        let (text, _) = shown(&menu("filter", &st(json!({ "items": { "select_page": { "grayed": true }, "select_system": { "grayed": true } } }))).unwrap());
        assert!(text.contains("|#Select the entire page\tCtrl+Alt+A|#Select the entire system\tCtrl+Shift+A|Select every bar"), "{text}");
        // (on the ribbon: the four in their group, before Filter by)
        let (f, s) = frame(json!({ "w": 1400, "tab": "filter" }));
        let ids: Vec<_> = bar(&f, &s, &MockFonts).boxes.iter().filter_map(|x| match &x.hit { Hit::Item(i) => Some(i.clone()), _ => None }).collect();
        assert_eq!(ids, ["select_all", "select_page", "select_system", "select_instrument", "filter_by"]);
        assert_eq!(*acts.last().unwrap(), json!({ "act": "filter", "filter": "ornaments" }));
    }

    #[test]
    fn unknown_tab() { assert!(menu("nope", &State::default()).is_none()) }
}
