//! The editor's state, owned by the core (the
//! state's owner). What the script's `st` held for the view (its scroll and zoom), the settings it
//! shows by (the palette, following, page mode, the staff's size...) and note input (whether it's
//! on, its caret, the value being entered). The script reads it through a copy it keeps and writes
//! each change here (score/editor.lua's proxy of `st`); the actions that move into the core next
//! (step 3's second part) read and change it here, and the script takes their changes at its next
//! frame (`version`).

use std::fmt::Write;

use score_host::Host;

/// a field's value as the script gives it: a number, a boolean, or none
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field { Nil, Num(f64), Bool(bool) }

/// what a field holds: a number, a number or none, a boolean
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind { Num, OptNum, Bool }

macro_rules! editor {
    ($( $name:ident : $kind:ident = $default:expr ),* $(,)?) => {
        /// the editor's state (see the module's comment); the fields as the script names them
        #[derive(Clone, Debug)]
        pub struct Editor {
            $( pub $name: editor!(@ty $kind), )*
            /// moves when the core changes a field (the script then takes them all again)
            pub version: u64,
            /// the bar selection (Sibelius's passage: sel_bars.rs), the script's st.sel_bars
            pub passage: Option<crate::sel_bars::Passage>,
            /// the marking selected (sel_mark.rs), the script's st.sel_mark
            pub mark: Option<crate::sel_mark::Mark>,
            /// the dialog in the view (view_dialog.rs), the script's st.dialog; and the one OK last
            /// closed (opened again with the problem its answer said)
            pub dialog: Option<crate::view_dialog::Dialog>,
            pub last_dialog: Option<crate::view_dialog::Dialog>,
            /// what the editor says (messages.rs): the banner's question, the toasts, the message where
            /// the score would be (the script's st.said, st.notice, st.message)
            pub said: Option<crate::messages::Said>,
            pub toasts: Vec<crate::messages::Toast>,
            pub message: Option<String>,
            /// the toasts that the music font is missing and that a newer version was installed, said (once while
            /// the editor is open)
            pub font_told: bool,
            pub updated_seen: bool,
            /// Instrument Setup's and MIDI Setup's view (setup_view.rs), the script's PV.setup's
            pub setup: Option<crate::setup_view::Setup>,
            /// the Export panel while it's open (export_panel.rs), and what it said last (opened with next)
            pub export: Option<crate::export_panel::Panel>,
            pub export_choice: crate::export_panel::Choice,
            /// the Keyboard shortcuts panel while it's open (shortcuts_panel.rs), and the user's own keys
            /// (bindings.rs: the keys pressed go by them, the menus name them)
            pub shortcuts: Option<crate::shortcuts_panel::Panel>,
            /// the Settings window while it's open (settings_panel.rs)
            pub settings: Option<crate::settings_panel::Panel>,
            pub keys: crate::bindings::Bindings,
            /// a video being exported (export.rs's export_video, the app's): its modal, over everything
            pub video: Option<crate::export_panel::Progress>,
            /// the banner's buttons where they were last drawn (above.rs), each with its id
            pub banner: Vec<(String, crate::setup_view::Cell)>,
            /// recorded rubato as shown (rubato_view.rs): the recording going on, as last answered
            /// (live.rs's), and its result shown after (the script's st.rubato, st.rubato_result)
            pub recording: Option<crate::rubato_view::Rec>,
            pub rubato_result: Option<crate::rubato_view::RResult>,
            /// the other selections (sel_other.rs): a box's markings, a break's mark, a barline, a
            /// span in a dynamics row, Shift+click's anchor
            pub others: crate::sel_other::Others,
            /// the radial note menu while it's open (radial_view.rs)
            pub radial: Option<crate::radial_view::Radial>,
            /// what each item of the menu last offered does (score_menus.rs), until one is picked
            pub menu: Vec<serde_json::Value>,
            /// the ribbon toolbar's tab shown (the user's setting) and the ribbon as last drawn
            /// (ribbon_view.rs), the script's st.ribbon_tab
            pub ribbon_tab: String,
            pub ribbon: crate::ribbon_view::Ribbon,
            /// the note palette as last drawn (palette.rs)
            pub palette_drawn: Option<(crate::palette::Frame, String)>,
            /// the lyrics being typed (lyrics.rs)
            pub lyric: Option<crate::lyrics::Lyric>,
            /// the mouse's press (press_view.rs), the script's st.mouse_down's plain facts
            pub press: Option<crate::press_view::Press>,
            /// when the view was last moved by hand (scroll.rs: following waits), by REAPER's clock
            pub hand: Option<f64>,
            /// a tick to bring into view once the score is laid out after what put it there (scroll.rs's
            /// reveal: a note entered, the caret after it, the line it's on maybe moved by it)
            pub reveal: Option<f64>,
            /// the marking the press took hold of, as the layout had it then
            pub held: Option<crate::press_view::Held>,
            /// ...and drags up or down (lifts.rs)
            pub lift: Option<crate::lifts::Lift>,
            /// ...or the staff, the room above it (spacing.rs)
            pub room: Option<crate::spacing::RoomDrag>,
            /// what was copied, to be pasted (copy_acts.rs)
            pub clip: Option<std::rc::Rc<crate::copy_acts::Taken>>,
            /// the key the score was last laid out in ("fifths,minor"): kept with the project by the
            /// first edit (desk.rs's guarded)
            pub score_key: Option<String>,
            /// what's being dragged, laid out where it goes (press_view.rs's press_live), the script's
            /// st.drag
            pub drag: Option<crate::core::Drag>,
            /// each staff's room above and below as first spaced, by its extent key (rebuild_opts.rs:
            /// given to every layout after), the script's st.staff_extents
            pub staff_extents: std::collections::HashMap<String, (f64, f64)>,
            /// Focus on staves: the tracks shown (by GUID; shown.rs), none every one; the script's
            /// st.focus
            pub focus: Option<std::collections::HashSet<String>>,
            /// playback through the repeats (repeats.rs)
            pub playing: crate::repeats::Follow,
            /// what's kept from one frame to the next (frame.rs)
            pub frame: crate::frame::Frame,
        }
        impl Default for Editor {
            fn default() -> Self { Editor { $( $name: $default, )* version: 0, passage: None, mark: None, dialog: None, last_dialog: None, said: None, toasts: vec![], message: None, font_told: false, updated_seen: false, setup: None, export: None, export_choice: Default::default(), shortcuts: None, settings: None, keys: Default::default(), video: None, banner: vec![], recording: None, rubato_result: None, others: Default::default(), radial: None, menu: vec![],
                                 ribbon_tab: "layout".into(), ribbon: Default::default(), palette_drawn: None, lyric: None, press: None, hand: None, reveal: None, held: None, lift: None, room: None, clip: None, score_key: None, drag: None, staff_extents: Default::default(), focus: None, playing: Default::default(), frame: Default::default() } }
        }
        impl Editor {
            /// the fields' names
            pub const FIELDS: &'static [&'static str] = &[$( stringify!($name) ),*];
            fn kind(name: &str) -> Option<Kind> {
                match name { $( stringify!($name) => Some(Kind::$kind), )* _ => None }
            }
            /// a field's value (None: no such field)
            pub fn get(&self, name: &str) -> Option<Field> {
                match name { $( stringify!($name) => Some(editor!(@get $kind, self.$name)), )* _ => None }
            }
            fn put(&mut self, name: &str, v: Field) {
                match name { $( stringify!($name) => { self.$name = editor!(@put $kind, v, self.$name) } )* _ => {} }
            }
        }
    };
    (@ty Num) => { f64 };
    (@ty OptNum) => { Option<f64> };
    (@ty Bool) => { bool };
    (@get Num, $v:expr) => { Field::Num($v) };
    (@get OptNum, $v:expr) => { $v.map_or(Field::Nil, Field::Num) };
    (@get Bool, $v:expr) => { Field::Bool($v) };
    (@put Num, $v:expr, $old:expr) => { if let Field::Num(x) = $v { x } else { $old } };
    (@put OptNum, $v:expr, $old:expr) => { if let Field::Num(x) = $v { Some(x) } else { None } };
    (@put Bool, $v:expr, $old:expr) => { matches!($v, Field::Bool(true)) };
}

editor! {
    // the view: its scroll (pixels) and zoom (pixels a staff space)
    scroll_x: Num = 0.0,
    scroll_y: Num = 0.0,
    sp: Num = 9.0,
    // the settings it shows by
    follow: Bool = true,
    palette: Bool = true,
    radial_menu: Bool = true,
    spacing: Num = 1.0,
    default_staff_gap: Num = 0.0,
    default_group_gap: Num = 3.0,
    show_diff: Bool = false,
    page: Bool = true,
    staff_mm: Num = 7.0,
    // the paper (mm; pages.rs)
    paper_w: Num = 210.0,
    paper_h: Num = 297.0,
    margin: Num = 12.0,
    // a cue's notes, to a note (cues.rs)
    cue_scale: Num = 0.5,
    // a stem's beam or flag: how far from its notehead, by default (spaces; Engraving settings)
    stem_len: Num = 2.5,
    // note input: on, its caret (a tick) and staff, the value being entered (its length in ticks,
    // dots, tuplet), the voice, the last pitch, a grace note next, rests entered (the palette's rest: the
    // note under the mouse a rest, a click's a rest)
    input: Bool = false,
    caret: OptNum = None,
    caret_staff: Num = 1.0,
    dur: Num = 960.0,
    dots: Num = 0.0,
    last_pitch: Num = 72.0,
    tuplet: OptNum = None,
    voice: OptNum = None,
    grace_next: Bool = false,
    rest_next: Bool = false,
    // the selection: one piece of a tied note selected on its own (its tick: the script's
    // st.sel_piece, while that note is the only one selected)
    piece_tick: OptNum = None,
    // the score edited with bars selected: their notes selected again once it's laid out again
    // (sel_bars.rs's check_passage)
    reselect: Bool = false,
    // the mouse: the right button held (its press seen), a press that closed a dialog held (nothing
    // under it sees it), the notes dragged up or down (steps, in the key of fifths: laid out so)
    right_down: Bool = false,
    dialog_held: Bool = false,
    drag_steps: OptNum = None,
    drag_fifths: OptNum = None,
}

/// the pages as they are in the script's window, in pixels: the window (w, h), where the score's area
/// starts (gutter: the palette's width; toolbar: its height), the screen's density (ui: pixels a point), the
/// room around the pages (pad: 20 points) and between them (gap: 24), their count, mm a staff space and paper
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Window { pub w: f64, pub h: f64, pub gutter: f64, pub toolbar: f64, pub pad: f64, pub gap: f64, pub ui: f64, pub count: f64, pub space: f64, pub paper: crate::pages::Paper }

impl Window {
    /// the window a call gives (PV.view: { layout: whether a score is shown, w, h, gutter, toolbar, ui }), with
    /// the pages in it; none: no score shown
    pub fn of(v: &serde_json::Value, pages: Option<&crate::pages::Pages>) -> Result<Option<Window>, String> {
        let shown = v.get("layout").and_then(serde_json::Value::as_bool) == Some(true);
        let Some(pages) = pages.filter(|_| shown) else { return Ok(None) };
        let n = |k: &str| v.get(k).and_then(serde_json::Value::as_f64).filter(|x| x.is_finite()).ok_or_else(|| format!("editor: the view has no {k}"));
        let ui = n("ui")?;
        let px = |points: f64| (points * ui + 0.5).floor();
        let w = Window { w: n("w")?, h: n("h")?, gutter: n("gutter")?, toolbar: n("toolbar")?, pad: px(20.0), gap: px(24.0), ui,
                         count: pages.count as f64, space: pages.space, paper: pages.paper };
        if w.space <= 0.0 || w.ui <= 0.0 { return Err("editor: the view's pages or density are none".into()) }
        Ok(Some(w))
    }
    /// a page's width at zoom sp (pixels a staff space), worked out in the order the script had it, to
    /// the last digit
    pub fn page_w(&self, sp: f64) -> f64 { self.paper.w * (sp / self.space) }
    /// ...and its height
    pub fn page_h(&self, sp: f64) -> f64 { self.paper.h * (sp / self.space) }
    /// the row of pages' width at zoom sp
    pub fn row_w(&self, sp: f64) -> f64 { self.count * self.page_w(sp) + (self.count - 1.0).max(0.0) * self.gap }
}

/// a point `c` pixels into the row of pages (from the first page's left edge) at pages `pw0` wide,
/// where it is at pages `pw1` wide: the pages scale, the gaps between them don't
pub fn row_point(c: f64, pw0: f64, pw1: f64, gap: f64) -> f64 {
    if pw0 <= 0.0 { return c }
    let k = pw1 / pw0;
    if c < 0.0 { return c * k }
    let i = (c / (pw0 + gap)).floor();
    let u = c - i * (pw0 + gap);
    i * (pw1 + gap) + u.min(pw0) * k + (u - pw0).max(0.0)
}

/// where the user's settings are saved (REAPER's ExtState section)
pub const SECTION: &str = "ScoreEditor";

/// the switches the editor's toolbar and View menu turn on and off (tab_menus.rs's act switch), each
/// saved as a setting: the field, its setting's key
pub const SWITCHES: &[(&str, &str)] = &[("follow", "follow"), ("palette", "palette"), ("radial_menu", "radial_menu"), ("show_diff", "show_diff")];

impl Editor {
    /// a new editor's state, with the user's saved settings (Score Editor.lua's st read them): the
    /// zoom (space: pixels a staff space, in points), the switches (on unless saved "0"; red notes
    /// off unless "1"), the default gaps
    /// between staves and groups (0 to 12 spaces), a staff's height on the paper (mm)
    pub fn load(h: &dyn Host) -> Editor {
        let get = |k: &str| h.setting_get(SECTION, k);
        let num = |k: &str, d: f64| get(k).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(d);
        let on = |k: &str| get(k).as_deref() != Some("0");
        Editor {
            sp: num("space", 9.0),
            follow: on("follow"),
            palette: on("palette"),
            radial_menu: on("radial_menu"),
            default_staff_gap: num("default_staff_gap", 0.0).clamp(0.0, 12.0),
            default_group_gap: num("default_group_gap", 3.0).clamp(0.0, 12.0),
            show_diff: get("show_diff").as_deref() == Some("1"),
            staff_mm: num("staff_mm", 7.0),
            paper_w: num("paper_w", 210.0),
            paper_h: num("paper_h", 297.0),
            margin: num("margin", 12.0),
            cue_scale: num("cue_scale", 0.5).clamp(0.2, 1.0),
            stem_len: num("stem_len", 2.5).clamp(2.0, 6.0),
            ribbon_tab: crate::ribbon_view::saved_tab(h),
            keys: crate::bindings::Bindings::load(h),
            ..Editor::default()
        }
    }

    /// a switch turned (SWITCHES): on if it was off, saved as the user's setting; the core's change
    /// (the script takes it). Its value now
    pub fn switch(&mut self, h: &dyn Host, name: &str) -> Result<bool, String> {
        let (_, key) = SWITCHES.iter().find(|(n, _)| *n == name).ok_or_else(|| format!("editor: no switch {name:?}"))?;
        let on = !matches!(self.get(name), Some(Field::Bool(true)));
        self.change(name, Field::Bool(on))?;
        h.setting_set(SECTION, key, if on { "1" } else { "0" });
        Ok(on)
    }

    /// the paper the settings make
    pub fn paper(&self) -> crate::pages::Paper { crate::pages::Paper::of(self.paper_w, self.paper_h, self.margin) }

    /// where the first page's left edge and the pages' top are in the window
    pub fn origin(&self, win: &Window) -> (f64, f64) {
        let avail = win.w - win.gutter;
        (win.gutter + win.pad.max((avail - win.row_w(self.sp)) / 2.0) - self.scroll_x, win.toolbar + win.pad - self.scroll_y)
    }

    /// page mode zoomed to sp (1.5 to 30 points a staff space), the point (ax, ay) of the window
    /// staying where it is (none: the score area's centre): across, found from where the pages are,
    /// centred or not, and kept there once they're wider than the window, the gaps between them not
    /// scaling; while they fit, they stay centred. Saved as the user's zoom (in points). Not kept
    /// within the score: clamped after (scroll.rs). Was the script's set_zoom
    pub fn zoom(&mut self, h: &dyn Host, sp: f64, anchor: Option<(f64, f64)>, win: &Window) -> Result<(), String> {
        if !sp.is_finite() { return Err("editor: zoom to no size".into()) }
        let sp = sp.min(30.0 * win.ui).max(1.5 * win.ui);   // (1.5: a staff of 6 points, an overview)
        let (ax, ay) = anchor.unwrap_or((win.gutter + (win.w - win.gutter) / 2.0, win.toolbar + (win.h - win.toolbar) / 2.0));
        let k = sp / self.sp;
        let pw0 = win.page_w(self.sp);
        let (left0, top0) = self.origin(win);
        let (cx, cy) = (ax - left0, ay - top0);
        let pw1 = win.page_w(sp);
        let mut z = self.clone();
        z.sp = sp;
        z.scroll_x = 0.0;
        let left = z.origin(win).0;
        self.change("sp", Field::Num(sp))?;
        self.change("scroll_x", Field::Num(left - (ax - row_point(cx, pw0, pw1, win.gap))))?;
        self.change("scroll_y", Field::Num(win.toolbar + win.pad + cy * k - ay))?;
        h.setting_set(SECTION, "space", &format!("{}", sp / win.ui));
        Ok(())
    }

    /// a field set by the script: Err when it has no such field, or the value isn't of its kind
    /// (none for a boolean: false)
    pub fn set(&mut self, name: &str, v: Field) -> Result<(), String> {
        let kind = Self::kind(name).ok_or_else(|| format!("editor: no field {name:?}"))?;
        let ok = match (kind, v) {
            (Kind::Num, Field::Num(x)) | (Kind::OptNum, Field::Num(x)) => x.is_finite(),
            (Kind::OptNum, Field::Nil) | (Kind::Bool, Field::Bool(_)) | (Kind::Bool, Field::Nil) => true,
            _ => false,
        };
        if !ok { return Err(format!("editor: {name} can't be {v:?}")) }
        self.put(name, v);
        Ok(())
    }

    /// a field changed by the core itself: the script takes it at its next frame
    pub fn change(&mut self, name: &str, v: Field) -> Result<(), String> {
        self.set(name, v)?;
        self.version += 1;
        Ok(())
    }

    /// every field, as a Lua chunk returning { name = value, ... } (none left out); the passage as
    /// sel_bars = { a = { key, bar }, b = { key, bar } }, the marking selected as sel_mark = its place, the dialog as dialog = { title, focus, error,
    /// fields, hits }, what it says as said, notice, message (messages.rs), the Setups' view as setup, recorded rubato as rubato, rubato_result, the other
    /// selections as sel_marks, sel_break, sel_barline, dyn_span, anchor, the radial menu open as radial, the ribbon's
    /// tab as ribbon_tab, Focus on staves on as focus, something dragged laid
    /// out where it goes as drag
    pub fn lua(&self) -> String {
        let mut o = String::from("return {");
        for name in Self::FIELDS {
            match self.get(name) {
                Some(Field::Num(x)) => { let _ = write!(o, "{name}={x:?},"); }
                Some(Field::Bool(b)) => { let _ = write!(o, "{name}={b},"); }
                _ => {}
            }
        }
        if let Some(p) = &self.passage {
            let _ = write!(o, "sel_bars={},", crate::wire::lua(&p.value()).trim_start_matches("return "));
        }
        if let Some(m) = &self.mark { let _ = write!(o, "sel_mark={},", m.i); }
        if let Some(d) = &self.dialog {
            let _ = write!(o, "dialog={},", crate::wire::lua(&d.value()).trim_start_matches("return "));
        }
        if let Some(v) = self.setup_value() {
            let _ = write!(o, "setup={},", crate::wire::lua(&v).trim_start_matches("return "));
        }
        if let Some(p) = &self.export {
            let _ = write!(o, "export={},", crate::wire::lua(&p.value()).trim_start_matches("return "));
        }
        if let Some(p) = &self.settings {
            let _ = write!(o, "settings={},", crate::wire::lua(&p.value()).trim_start_matches("return "));
        }
        if let Some(p) = &self.shortcuts {
            let _ = write!(o, "shortcuts={},", crate::wire::lua(&p.value()).trim_start_matches("return "));
        }
        let _ = write!(o, "ribbon_tab={},", crate::wire::lua(&serde_json::json!(self.ribbon_tab)).trim_start_matches("return "));
        if self.focus.is_some() { o.push_str("focus=true,") }
        if self.drag.is_some() { o.push_str("drag=true,") }
        if let Some(v) = self.press_value() {
            let _ = write!(o, "press={},", crate::wire::lua(&v).trim_start_matches("return "));
        }
        if let Some(v) = self.radial_value() {
            let _ = write!(o, "radial={},", crate::wire::lua(&v).trim_start_matches("return "));
        }
        if let serde_json::Value::Object(m) = self.others_value() {
            for (k, v) in m { let _ = write!(o, "{k}={},", crate::wire::lua(&v).trim_start_matches("return ")); }
        }
        if let serde_json::Value::Object(m) = self.rubato_value() {
            for (k, v) in m { let _ = write!(o, "{k}={},", crate::wire::lua(&v).trim_start_matches("return ")); }
        }
        if let serde_json::Value::Object(m) = self.messages_value() {
            for (k, v) in m { let _ = write!(o, "{k}={},", crate::wire::lua(&v).trim_start_matches("return ")); }
        }
        o.push('}');
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_set_by_kind() {
        let mut e = Editor::default();
        e.set("scroll_x", Field::Num(12.5)).unwrap();
        e.set("caret", Field::Num(960.0)).unwrap();
        e.set("input", Field::Bool(true)).unwrap();
        assert_eq!((e.scroll_x, e.caret, e.input), (12.5, Some(960.0), true));
        e.set("caret", Field::Nil).unwrap();
        e.set("input", Field::Nil).unwrap();
        assert_eq!((e.caret, e.input), (None, false));
        assert!(e.set("sp", Field::Nil).is_err(), "a number can't be none");
        assert!(e.set("sp", Field::Num(f64::NAN)).is_err());
        assert!(e.set("follow", Field::Num(1.0)).is_err());
        assert!(e.set("nothing", Field::Num(1.0)).is_err());
        assert_eq!(e.version, 0, "the script's writes don't move it");
        e.change("dots", Field::Num(2.0)).unwrap();
        assert_eq!((e.dots, e.version), (2.0, 1));
    }

    #[test]
    fn its_copy_for_the_script() {
        let mut e = Editor::default();
        e.set("tuplet", Field::Num(3.0)).unwrap();
        let t = e.lua();
        assert!(t.starts_with("return {scroll_x=0.0,scroll_y=0.0,sp=9.0,follow=true,"), "{t}");
        assert!(t.contains("tuplet=3.0,") && !t.contains("caret=") && t.contains("caret_staff=1.0,"), "{t}");
        assert_eq!(Editor::FIELDS.len(), 33);
    }

    use score_host::{Cc, Clip};

    /// the settings a host has saved
    struct Saved(std::cell::RefCell<std::collections::HashMap<String, String>>);
    impl Host for Saved {
        fn setting_get(&self, section: &str, key: &str) -> Option<String> {
            assert_eq!(section, SECTION);
            self.0.borrow().get(key).cloned()
        }
        fn setting_set(&self, section: &str, key: &str, value: &str) -> bool {
            assert_eq!(section, SECTION);
            self.0.borrow_mut().insert(key.into(), value.into());
            true
        }
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
    }

    #[test]
    fn zoom_keeps_the_point_under_the_mouse() {
        let h = Saved(Default::default());
        // two pages (5 mm a space: 42 spaces wide), a window of 1100 x 700 past a 80 px palette and
        // a 30 px toolbar
        let win = Window { w: 1100.0, h: 700.0, gutter: 80.0, toolbar: 30.0, pad: 20.0, gap: 24.0, ui: 1.0, count: 2.0, space: 5.0, ..Default::default() };
        let mut e = Editor { sp: 10.0, scroll_x: 300.0, scroll_y: 200.0, ..Editor::default() };
        let at = |e: &Editor, page: f64, x: f64| e.origin(&win).0 + page * (win.page_w(e.sp) + win.gap) + x * win.page_w(e.sp);
        let mx = at(&e, 1.0, 0.25);
        let y = |e: &Editor, py: f64| e.origin(&win).1 + py * e.sp;
        let my = y(&e, 30.0);
        e.zoom(&h, 12.0, Some((mx, my)), &win).unwrap();
        assert_eq!(e.sp, 12.0);
        assert!((at(&e, 1.0, 0.25) - mx).abs() < 1e-9 && (y(&e, 30.0) - my).abs() < 1e-9, "{} {}", at(&e, 1.0, 0.25), mx);
        assert_eq!(h.0.borrow().get("space").map(String::as_str), Some("12"));
        e.zoom(&h, 500.0, None, &win).unwrap();
        assert_eq!(e.sp, 30.0, "at most 30 points");
        // pages that fit: no scroll across past their left (the clamp after it makes it 0: centred)
        let mut small = Editor { sp: 2.0, ..Editor::default() };
        small.zoom(&h, 2.2, Some((100.0, 100.0)), &win).unwrap();
        assert!(small.scroll_x <= 0.0, "{}", small.scroll_x);
        assert_eq!(row_point(1190.0 + 10.0, 1190.0, 1309.0, 24.0), 1309.0 + 10.0);
    }

    #[test]
    fn the_users_settings() {
        let h = Saved(Default::default());
        let e = Editor::load(&h);
        assert_eq!((e.sp, e.follow, e.palette, e.show_diff, e.default_group_gap), (9.0, true, true, false, 3.0));
        for (k, v) in [("space", "12.5"), ("follow", "0"), ("show_diff", "1"), ("default_group_gap", "40"), ("staff_mm", "x")] {
            h.setting_set(SECTION, k, v);
        }
        let mut e = Editor::load(&h);
        assert_eq!((e.sp, e.follow, e.show_diff, e.default_group_gap, e.staff_mm), (12.5, false, true, 12.0, 7.0));
        assert_eq!(e.switch(&h, "follow"), Ok(true));
        assert_eq!((e.follow, e.version), (true, 1));
        assert_eq!(e.switch(&h, "palette"), Ok(false));
        assert_eq!(h.0.borrow().get("palette").map(String::as_str), Some("0"));
        assert!(Editor::load(&h).follow && !Editor::load(&h).palette, "saved");
        assert!(e.switch(&h, "sp").is_err(), "a number is no switch");
    }
}
