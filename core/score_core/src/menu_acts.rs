//! What the marking menus, the dictionary and the settings' dialogs do
//! (was Score Editor.lua's slur_menu, set_slur_shape, PV.flip_slur,
//! PV.mark_menu, PV.text_pin, PV.is_hidden, dynamics_menu, custom_dictionary_menu, add_custom_entry,
//! select_custom_effect, save_custom_dictionary, add_note_text_mark, page_setup_input,
//! PV.layout_settings, PV.transposition_input, PV.link_menu, the credits' dialog and the View menu's
//! instruments shown). Through desk.rs; actions.rs calls them by their names. What has to be typed
//! first is asked (bar_acts.rs's ask). What has to be picked in a menu first too: the act answers with
//! the menu (pick), and is done again with the item picked (picked: its number, from 1).

use score_host::{Host, Track};
use serde_json::{json, Value};

use crate::actions::{int, need, text};
use crate::bar_acts::typed;
use crate::desk::Edits;
use crate::editor::{Field, SECTION};
use crate::menus::{custom_dictionary, custom_label, Item, CUSTOM_EFFECTS, DYNAMICS};
use crate::pages::Paper;
use crate::press_view::Held;
use crate::profiles::c_g;
use crate::rebuild_opts::{lane_of, Lane, CC_NAMES, LANE_KEY, LANE_LAST};
use crate::project::{self, lua_tostring, CREDITS};
use crate::theory;
use crate::track::{self, tonumber, Num};
use crate::{query, repeats, writes};

/// the playback effects a custom marking can have (CUSTOM_EFFECTS), as their menu names them
const EFFECT_LABELS: [&str; CUSTOM_EFFECTS.len()] = [
    "No playback effect", "Staccato", "Staccatissimo", "Legato (ends a staccato text)", "Tenuto", "Accent", "Marcato",
    "Ordinary (ends the articulation texts)",
    "Pizzicato", "Arco / ord.", "Snap pizzicato", "Col legno", "Harmonics", "Flutter-tongue", "Sul tasto",
    "Sul ponticello", "Con sordino", "Straight mute", "Cup mute", "Bucket mute", "Harmon mute", "Plunger", "Vibrato",
    "Senza vibrato", "Molto vibrato", "ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "fp", "sfz",
];
/// the Link modes (how score and MIDI changes cross; the user's setting "link", none
/// Bidirectional) as their menu names them
const LINK_MODES: [(&str, &str); 4] = [("off", "Off"), ("push", "Push (score to MIDI)"), ("pull", "Pull (MIDI to score)"), ("bi", "Bidirectional")];

/// the page's settings: the editor's field and setting, with none saved anywhere
const PAGE_SETTINGS: [(&str, f64); 7] = [("staff_mm", 7.0), ("default_staff_gap", 0.0), ("default_group_gap", 3.0),
                                        ("paper_w", 210.0), ("paper_h", 297.0), ("margin", 12.0), ("cue_scale", 0.5)];
const PAGE_PROBLEM: &str = "Enter staff size from 3 to 12 mm, and spacing values from 0 to 12 spaces.";
const PAPER_PROBLEM: &str = "Write the paper as A4, Letter, A3, Tabloid, Legal or A5, with landscape after it if it lies on its side, or its width and height in mm, e.g. 230 x 305.";
const MARGIN_PROBLEM: &str = "Enter margins from 3 to 40 mm.";
const CUE_PROBLEM: &str = "Enter the cue notes' size as a part of a note's, from 0.2 to 1 (0.5: half).";
/// the engraving's settings (Engraving settings...), kept as the page's are
const ENGRAVING_SETTINGS: [(&str, f64); 1] = [("stem_len", 2.5)];
const STEM_PROBLEM: &str = "Enter the beams' and flags' distance from the notehead from 2 to 6 spaces (3.5: an octave).";
/// where the bar numbers are shown (Page setup's slider): as the project keeps it, its stop's name
const BAR_NUMBERS: [(&str, &str); 3] = [("", "Every bar"), ("system", "Start of each line"), ("none", "Hidden")];
const TRANSPOSITION_PROBLEM: &str = "Enter a whole number of semitones, + up or - down (a B-flat instrument: 2).";

/// without the white space around it, as Lua's "^%s*(.-)%s*$" has it
fn trim(s: &str) -> &str { s.trim_matches(|c| matches!(c, ' ' | '\t'..='\r')) }
/// a dialog's field k, trimmed
pub(crate) fn field<'v>(t: &[&'v str], k: usize) -> &'v str { trim(t.get(k).copied().unwrap_or("")) }

/// a marking's text as the dictionary keeps it: what isn't a letter, a digit, ".", "_", a space or "-"
/// as %XX
fn escape(t: &[u8]) -> String {
    t.iter().map(|&c| if c.is_ascii_alphanumeric() || b"._ -".contains(&c) { (c as char).to_string() } else { format!("%{c:02X}") }).collect()
}
/// a transposition as typed: its semitones
fn semitones(t: &str) -> Option<i64> {
    let v = tonumber(t.as_bytes())?.f();
    (v == v.floor() && v.abs() < 1e9).then_some(v as i64)
}

impl Edits<'_> {
    /// a menu to pick from first, its items as gfx.showmenu takes them: the act done again with the
    /// item picked (nothing, where none is)
    pub(crate) fn choose(&mut self, act: &str, facts: Value, items: &[String]) -> Result<bool, String> {
        self.answer.insert("pick".into(), json!({ "act": act, "facts": facts, "menu": items.join("|") }));
        Ok(false)
    }

    // ---- a marking's right-click menu ----

    /// whether the marking at place i (1-based) is hidden
    fn is_hidden(&mut self, i: usize) -> bool {
        let a = self.desk.act();
        let Some(m) = i.checked_sub(1).and_then(|i| a.lay.marks.get(i)) else { return false };
        let key = query::mark_key(m, &|s| a.ids.get(s).cloned()).into_bytes();
        project::hidden_marks(a.h).contains(&key)
    }
    /// its entry to hide it, or show it again
    fn hide_label(&mut self, i: usize) -> &'static str { if self.is_hidden(i) { "Show" } else { "Hide\tCtrl+Shift+H" } }

    /// a hairpin written as text (cresc. / decresc.) in place of its wedge: kept with its staff's track, a
    /// keyboard's on any of its hands' (None: no track)
    fn as_text(&mut self, m: &Held) -> Option<bool> {
        let s = self.staff(m.rec.staff)?;
        let tick = (m.rec.tick.unwrap_or(0.0) + 0.5).floor() as i64;
        let h = self.desk.act().h;
        Some(std::iter::once(s.track).chain(s.hands).any(|t| track::text_pins(h, t).contains(&tick)))
    }

    /// a marking right-clicked (i: its place, 1-based), then selected alone: hide or show it, delete it, a
    /// hairpin written as text or as a wedge
    fn mark_menu(&mut self, op: &Value) -> Result<bool, String> {
        let i = usize::try_from(need(op, "i")?).map_err(|_| "act: no such marking")?;
        let a = self.desk.act();
        let Some(m) = Held::of(a.lay, a.staves, i).filter(|_| a.shown) else { return Ok(false) };
        let picked = int(op, "picked");
        if picked.is_none() {
            a.ed.select_mark(a.lay, Some(i))?;
            a.ed.clear_passage();
        }
        if m.rec.kind == "repeat" {
            let h = self.desk.act().h;
            let (m1, m2) = repeats::sign_bars(h, &m.rec);
            let mut items = repeats::sign_items(h, &m.rec);
            items.extend([Item::line(), repeats::items(h, m1, m2)]);
            return self.offer(items)
        }
        if m.rec.kind == "tie" {
            return if picked == Some(1) { self.flip_tie() } else if picked.is_none() { self.choose("mark_menu", json!({ "i": i }), &["Flip\tX".into()]) } else { Ok(false) }
        }
        let text = if m.rec.kind == "pin" { self.as_text(&m) } else { None };
        match (picked, text) {
            (None, _) => {
                let mut items = vec![self.hide_label(i).to_string(), "Delete\tDelete".into()];
                match text {
                    Some(true) => items.push("Write as a hairpin".into()),
                    Some(false) => items.push(format!("Write as text ({})", if m.rec.label.as_deref() == Some("crescendo") { "cresc." } else { "decresc." })),
                    None => {}
                }
                self.choose("mark_menu", json!({ "i": i }), &items)
            }
            (Some(1), _) => self.desk.act().run(&json!({ "act": "hide_mark", "i": i })),
            (Some(2), _) => self.delete_selected_mark(),
            (Some(3), Some(on)) => self.hairpin_text(i, !on),
            _ => Ok(false),
        }
    }

    /// the slur selected right-clicked: its own shape again, delete it, hide or show it
    fn slur_menu(&mut self, op: &Value) -> Result<bool, String> {
        let Some((i, m)) = self.selected_slur() else { return Ok(false) };
        match int(op, "picked") {
            None => {
                let reset = if m.rec.curve.as_ref().is_some_and(|c| c.off.is_some()) { "Reset shape" } else { "#Reset shape" };
                let items = [reset.into(), "Delete slur".into(), String::new(), self.hide_label(i).to_string()];
                self.choose("slur_menu", json!({}), &items)
            }
            Some(1) => self.on_slur("reset slur shape", |h, t, which, tick| writes::set_slur_shape(h, t, which, tick, None)),
            Some(2) => self.delete_selected_mark(),
            Some(3) => self.desk.act().run(&json!({ "act": "hide_mark", "i": i })),
            Some(_) => Ok(false),
        }
    }
    fn selected_slur(&mut self) -> Option<(usize, Held)> {
        let a = self.desk.act();
        let i = a.ed.mark.as_ref().filter(|_| a.shown)?.i;
        Some((i, Held::of(a.lay, a.staves, i).filter(|m| m.rec.curve.is_some())?))
    }
    /// what's kept of the slur selected with its staff's track written, one undo step. X: to the other side
    /// of its notes (its shape by hand, made on this side, goes); its menu: its own shape again
    fn on_slur(&mut self, name: &str, f: impl FnOnce(&dyn Host, Track, &str, i64) -> Result<writes::Plan, String>) -> Result<bool, String> {
        let Some((_, m)) = self.selected_slur() else { return Ok(false) };
        let (Some(s), Some(tick)) = (self.staff(m.rec.staff), m.rec.tick) else { return Ok(false) };
        self.step(name, |d| {
            let mut a = d.desk.act();
            let plan = f(a.h, s.track, &s.key("slurs"), tick as i64)?;
            a.write_track(s.track, &plan);
            Ok(true)
        })
    }

    /// X on the tie selected: to the other side of its notes, or back to its own (kept with its staff's
    /// markings moved by hand, by layout.rs's tie_key), one undo step
    fn flip_tie(&mut self) -> Result<bool, String> {
        let a = self.desk.act();
        let m = a.ed.mark.as_ref().filter(|_| a.shown).and_then(|m| Held::of(a.lay, a.staves, m.i)).filter(|m| m.rec.kind == "tie");
        let Some(m) = m else { return Ok(false) };
        let Some(s) = self.staff(m.rec.staff) else { return Ok(false) };
        let key = crate::layout::mark_key(&m.rec);
        self.step("flip tie", |d| {
            let mut a = d.desk.act();
            let which = s.key("marks_dy");
            let flipped = track::mark_offsets(a.h, s.track, &which).iter().any(|(k, v)| k == key.as_bytes() && v.f() != 0.0);
            let plan = writes::set_mark_offset(a.h, s.track, &which, key.as_bytes(), (!flipped).then_some(1.0));
            a.write_track(s.track, &plan);
            Ok(true)
        })
    }

    // ---- the notes' dynamics, texts and custom markings ----

    /// Ctrl+E: a dynamic for the selected notes, or for the place chosen in a dynamics row
    fn dynamics_menu(&mut self, op: &Value) -> Result<bool, String> {
        if let Some(k) = int(op, "picked") {
            let Some(name) = usize::try_from(k - 2).ok().and_then(|k| DYNAMICS.get(k)) else { return Ok(false) };
            return self.mark_act("dynamic", &json!({ "name": name })).unwrap_or(Ok(false))
        }
        let a = self.desk.act();
        if !(a.shown && a.ed.others.dyn_span.is_some() || self.any_selected()) { return Ok(false) }
        let items: Vec<String> = std::iter::once("#Dynamics and accent").chain(DYNAMICS).map(String::from).collect();
        self.choose("dynamics_menu", json!({}), &items)
    }

    /// a text typed over the selected notes (class; title, prompt and default: the dialog's)
    fn typed_text(&mut self, op: &Value) -> Result<bool, String> {
        let class = text(op, "class");
        let Some(t) = typed(op) else {
            let fields = json!([[text(op, "prompt").unwrap_or(""), text(op, "default").unwrap_or("")]]);
            return self.ask(json!({ "act": "typed_text", "facts": { "class": class }, "title": text(op, "title").unwrap_or(""), "fields": fields }))
        };
        let t = field(&t, 0);
        if t.is_empty() { return Ok(false) }
        if t.len() > 80 { return self.problem("Marking text must be 80 characters or fewer.") }
        self.mark_act("text_mark", &json!({ "text": t, "class": class })).unwrap_or(Ok(false))
    }

    fn save_dictionary(&mut self, list: &[(Vec<u8>, String)]) {
        let lines: Vec<String> = list.iter().map(|(t, effect)| format!("{}|{effect}", escape(t))).collect();
        let mut a = self.desk.act();
        a.write_one("custom_markings", lines.join("\n").as_bytes());
        a.h.project_dirty();
    }
    /// a marking added to the project's dictionary: its text typed, its effect picked; then put on the
    /// selected notes (apply)
    fn add_marking(&mut self, op: &Value) -> Result<bool, String> {
        let apply = op.get("apply").is_some_and(|v| v == true);
        let Some(t) = typed(op) else {
            return self.ask(json!({ "act": "add_marking", "facts": { "apply": apply }, "title": "Add technique or marking", "fields": [["Displayed text", ""]] }))
        };
        let t = field(&t, 0);
        if t.is_empty() { return Ok(false) }
        if t.len() > 120 { return self.problem("Marking text must be 120 characters or fewer.") }
        let mut list = custom_dictionary(self.desk.act().h);
        if list.iter().any(|e| e.0 == t.as_bytes()) { return self.problem("That marking is already in the dictionary.") }
        let Some(k) = int(op, "picked") else {
            return self.choose("add_marking", json!({ "apply": apply, "typed": [t] }), &EFFECT_LABELS.map(String::from))
        };
        let effect = *usize::try_from(k - 1).ok().and_then(|k| CUSTOM_EFFECTS.get(k)).ok_or("act: no such effect")?;
        list.push((t.into(), effect.into()));
        self.save_dictionary(&list);
        if !apply { return Ok(false) }
        self.mark_act("custom", &json!({ "text": t, "effect": effect })).unwrap_or(Ok(false))
    }
    /// the dictionary's menu: a marking to add, one to take out
    fn dictionary(&mut self, op: &Value) -> Result<bool, String> {
        let mut list = custom_dictionary(self.desk.act().h);
        let Some(k) = int(op, "picked") else {
            let items: Vec<String> = std::iter::once("Add marking...".to_string()).chain(list.iter().map(|e| format!("Remove: {}", String::from_utf8_lossy(&custom_label(&e.0))))).collect();
            return self.choose("dictionary", json!({}), &items)
        };
        if k == 1 { return self.add_marking(&json!({})) }
        let k = usize::try_from(k - 2).ok().filter(|&k| k < list.len()).ok_or("act: no such marking")?;
        list.remove(k);
        self.save_dictionary(&list);
        Ok(false)
    }

    // ---- the score's and the instruments' settings ----

    /// the title, subtitle, composer and lyricist, typed
    fn credits(&mut self, op: &Value) -> Result<bool, String> {
        let mut a = self.desk.act();
        let Some(t) = typed(op) else {
            let now = project::credits(a.h);
            let fields: Vec<Value> = ["Title", "Subtitle", "Composer", "Lyricist"].iter().zip(now).enumerate().map(|(k, (label, (_, v)))| {
                let v = String::from_utf8_lossy(&v.unwrap_or_default()).into_owned();
                if k == 0 { json!([label, v, 240]) } else { json!([label, v]) }
            }).collect();
            return self.ask(json!({ "act": "credits", "facts": {}, "title": "Score: title and credits (shown in page mode)", "fields": fields }))
        };
        for (k, name) in CREDITS.iter().enumerate() { a.write_one(&format!("credit_{name}"), field(&t, k).as_bytes()) }
        Ok(true)
    }

    /// the staves' height, the room between them, the paper and the cue notes' size, typed: the project's, and the user's
    /// for new ones; where the bar numbers are shown, picked: the project's
    fn page_setup(&mut self, op: &Value) -> Result<bool, String> {
        let mut a = self.desk.act();
        let numbers = a.h.project_get_bytes(SECTION, "bar_numbers").unwrap_or_default();
        let numbers_at = BAR_NUMBERS.iter().position(|m| m.0.as_bytes() == numbers).unwrap_or(0);
        let Some(t) = typed(op) else {
            let g = |v: f64| c_g(v, 6);
            let fields = json!([["Staff size (mm, 3 to 12)", g(a.ed.staff_mm), 80], ["Default staff spacing (0 to 12 spaces)", g(a.ed.default_staff_gap)],
                                ["Default space between groups (0 to 12 spaces)", g(a.ed.default_group_gap)],
                                ["Paper (A4, Letter landscape, 230 x 305...)", a.ed.paper().name()], ["Margins (mm, 3 to 40)", g(a.ed.margin)],
                                ["Cue notes' size (to a note's, 0.2 to 1)", g(a.ed.cue_scale)],
                                ["Bar numbers", numbers_at.to_string(), 0, BAR_NUMBERS.map(|m| m.1)]]);
            return self.ask(json!({ "act": "page_setup", "facts": {}, "title": "Page setup", "fields": fields }))
        };
        let within = |k: usize, lo: f64| tonumber(field(&t, k).as_bytes()).filter(|n| (lo..=12.0).contains(&n.f()));
        let (Some(mm), Some(staff), Some(group)) = (within(0, 3.0), within(1, 0.0), within(2, 0.0)) else { return self.problem(PAGE_PROBLEM) };
        // (the paper, the margins: left as they are where nothing's typed)
        let (paper, margin) = (field(&t, 3), field(&t, 4));
        let Some((w, h)) = (if paper.trim().is_empty() { Some((a.ed.paper().w, a.ed.paper().h)) } else { Paper::read(paper) }) else { return self.problem(PAPER_PROBLEM) };
        let Some(m) = (if margin.trim().is_empty() { Some(a.ed.margin) } else { tonumber(margin.as_bytes()).map(Num::f).filter(|m| (3.0..=40.0).contains(m)) }) else { return self.problem(MARGIN_PROBLEM) };
        let cue = field(&t, 5);
        let Some(cue) = (if cue.trim().is_empty() { Some(a.ed.cue_scale) } else { tonumber(cue.as_bytes()).map(Num::f).filter(|c| (0.2..=1.0).contains(c)) }) else { return self.problem(CUE_PROBLEM) };
        let mm_of = |v: f64| (Num::F(v), c_g(v, 6));
        for ((key, _), (n, v)) in PAGE_SETTINGS.iter().zip([(mm, c_g(mm.f(), 6)), (staff, lua_tostring(staff)), (group, lua_tostring(group)), mm_of(w), mm_of(h), mm_of(m), mm_of(cue)]) {
            a.ed.change(key, Field::Num(n.f()))?;
            a.h.setting_set(SECTION, key, &v);
            a.write_one(key, v.as_bytes());
        }
        // (the bar numbers: left as they are where no stop is given)
        let picked = field(&t, 6).parse::<usize>().ok().filter(|&k| k < BAR_NUMBERS.len()).unwrap_or(numbers_at);
        if picked != numbers_at { a.write_one("bar_numbers", BAR_NUMBERS[picked].0.as_bytes()) }
        Ok(true)
    }
    /// how far a stem's beam or flag is from its notehead by default, typed: the project's, and the user's for new ones
    fn engraving(&mut self, op: &Value) -> Result<bool, String> {
        let mut a = self.desk.act();
        let Some(t) = typed(op) else {
            let fields = json!([["Beam and flag distance from the notehead (spaces, 2 to 6)", c_g(a.ed.stem_len, 6), 80]]);
            return self.ask(json!({ "act": "engraving", "facts": {}, "title": "Engraving settings", "fields": fields }))
        };
        // (left as it is where nothing's typed)
        let stem = field(&t, 0);
        let Some(stem) = (if stem.trim().is_empty() { Some(a.ed.stem_len) } else { tonumber(stem.as_bytes()).map(Num::f).filter(|s| (2.0..=6.0).contains(s)) })
            else { return self.problem(STEM_PROBLEM) };
        let v = c_g(stem, 6);
        a.ed.change("stem_len", Field::Num(stem))?;
        a.h.setting_set(SECTION, "stem_len", &v);
        a.write_one("stem_len", v.as_bytes());
        Ok(true)
    }

    /// the page's and the engraving's settings as the project keeps them, else the user's: when the editor opens (seed: the
    /// project then given those it doesn't have) and after an undo
    fn page_settings(&mut self, op: &Value) -> Result<bool, String> {
        let seed = op.get("seed").is_some_and(|v| v == true);
        let mut a = self.desk.act();
        a.ed.change("spacing", Field::Num(1.0))?;
        for &(key, default) in PAGE_SETTINGS.iter().chain(&ENGRAVING_SETTINGS) {
            let mut v = a.h.project_get_bytes(SECTION, key).unwrap_or_default();
            if seed && v.is_empty() {
                let now = match a.ed.get(key) { Some(Field::Num(x)) => x, _ => default };
                v = lua_tostring(Num::F(now)).into_bytes();
                a.write_one(key, &v);
            }
            let n = tonumber(&v).or_else(|| tonumber(a.h.setting_get(SECTION, key)?.as_bytes())).map_or(default, Num::f);
            a.ed.change(key, Field::Num(n))?;
        }
        Ok(true)
    }

    /// the track at this place in the project
    fn track_at(&mut self, i: &Value) -> Result<Track, String> {
        i.as_i64().and_then(|i| self.desk.act().h.track_at(i32::try_from(i).ok()?)).ok_or_else(|| format!("act: no track {i}"))
    }
    fn given_tracks(&mut self, op: &Value) -> Result<Vec<Track>, String> {
        op.get("tracks").and_then(Value::as_array).ok_or("act: no tracks")?.iter().map(|i| self.track_at(i)).collect()
    }

    /// what a staff's menu sets, kept with its tracks (writes: [track, key, value]...)
    fn staff_data(&mut self, op: &Value) -> Result<bool, String> {
        for w in op.get("writes").and_then(Value::as_array).ok_or("act: no writes")? {
            let t = self.track_at(&w[0])?;
            let (key, value) = w[1].as_str().zip(w[2].as_str()).ok_or("act: no such write")?;
            let a = self.desk.act();
            a.undo.set_track(a.h, t, key, value.as_bytes(), false);
        }
        Ok(true)
    }

    /// a staff's MIDI lane (staff: 1-based) shown, or hidden when it is: its track's setting (an Edit MIDI button's)
    fn midi_lane(&mut self, op: &Value) -> Result<bool, String> {
        let si = op.get("staff").and_then(Value::as_u64).ok_or("act: no staff")? as usize;
        let tracks = self.staff_tracks();
        let t = si.checked_sub(1).and_then(|k| tracks.get(k).copied().flatten()).ok_or("act: the staff has no track")?;
        let a = self.desk.act();
        match lane_of(a.h.track_get_bytes(t, LANE_KEY).as_deref()) {
            // (closed: what it showed kept, to open as it was)
            Some(now) => {
                a.undo.set_track(a.h, t, "lane_last", now.key().as_bytes(), false);
                a.undo.set_track(a.h, t, "lane", b"", false);
            }
            None => {
                let last = lane_of(a.h.track_get_bytes(t, LANE_LAST).as_deref()).unwrap_or(Lane::Velocity);
                a.undo.set_track(a.h, t, "lane", last.key().as_bytes(), false);
            }
        }
        Ok(true)
    }
    /// what a staff's MIDI lane shows (staff: 1-based), picked from its picker's menu: the velocities, a named
    /// controller, or another its track's MIDI has
    fn lane_menu(&mut self, op: &Value) -> Result<bool, String> {
        let si = op.get("staff").and_then(Value::as_u64).ok_or("act: no staff")? as usize;
        let tracks = self.staff_tracks();
        let t = si.checked_sub(1).and_then(|k| tracks.get(k).copied().flatten()).ok_or("act: the staff has no track")?;
        let a = self.desk.act();
        let now = lane_of(a.h.track_get_bytes(t, LANE_KEY).as_deref());
        // (the controllers its MIDI has on channel 1, those not named after the named ones)
        let mut used: Vec<i64> = a.h.track_clips(t).into_iter().flat_map(|c| a.h.ccs(c)).filter(|c| c.chanmsg == 0xB0 && c.chan == 0)
            .map(|c| c.msg2 as i64).filter(|n| !CC_NAMES.iter().any(|c| c.0 == *n)).collect();
        used.sort_unstable();
        used.dedup();
        let lanes: Vec<Lane> = std::iter::once(Lane::Velocity).chain(CC_NAMES.iter().map(|c| Lane::Cc(c.0))).chain(used.into_iter().map(Lane::Cc)).collect();
        let Some(k) = int(op, "picked") else {
            let items: Vec<String> = std::iter::once("#Show in this lane".to_string())
                .chain(lanes.iter().map(|&l| format!("{}{}", if Some(l) == now { "!" } else { "" }, l.name()))).collect();
            return self.choose("lane_menu", json!({ "staff": si }), &items)
        };
        let Some(&pick) = usize::try_from(k - 2).ok().and_then(|k| lanes.get(k)) else { return Ok(false) };
        if Some(pick) == now { return Ok(false) }
        a.undo.set_track(a.h, t, "lane", pick.key().as_bytes(), false);
        Ok(true)
    }
    /// every MIDI lane closed (the MIDI tab's Close all)
    fn close_lanes(&mut self) -> Result<bool, String> {
        let tracks = self.staff_tracks();
        let a = self.desk.act();
        let mut any = false;
        for t in tracks.into_iter().flatten() {
            if let Some(now) = lane_of(a.h.track_get_bytes(t, LANE_KEY).as_deref()) {
                a.undo.set_track(a.h, t, "lane_last", now.key().as_bytes(), false);
                a.undo.set_track(a.h, t, "lane", b"", false);
                any = true;
            }
        }
        Ok(any)
    }

    /// An instrument's transposition (written pitch minus sounding pitch; its tracks, its name) typed in
    /// semitones, up or down (its spelling theory.rs's interval). Empty, or the one its name gives: from the
    /// name again
    pub(crate) fn transposition(&mut self, op: &Value) -> Result<bool, String> {
        let list = self.given_tracks(op)?;
        let name = text(op, "name").unwrap_or("");
        let auto = theory::transposition(name).map_or(0, |t| t.semis);
        let Some(t) = typed(op) else {
            let first = *list.first().ok_or("act: no tracks")?;
            let now = track::transposition(self.desk.act().h, first).map_or(auto, |t| t.semis);
            let now = if now == 0 { "0".to_string() } else { format!("{now:+}") };
            return self.ask(json!({ "act": "transposition", "facts": { "tracks": op["tracks"], "name": name }, "fields": [["Semitones (+ up / - down)", now, 60]],
                                    "title": "Transposition: written pitch minus sounding pitch" }))
        };
        let v = field(&t, 0);
        let Some(semis) = (if v.is_empty() { Some(auto) } else { semitones(v) }) else { return self.problem(TRANSPOSITION_PROBLEM) };
        let set = (semis != auto).then(|| theory::interval(semis));
        let plan = writes::set_transposition(set.as_ref().map(|t| t.semis as f64), set.as_ref().map(|t| t.steps as f64));
        for t in list { self.desk.act().write_track(t, &plan) }
        Ok(true)
    }

    /// the Link mode, picked
    fn link_menu(&mut self, op: &Value) -> Result<bool, String> {
        let h = self.desk.act().h;
        let Some(k) = int(op, "picked") else {
            let now = h.setting_get(SECTION, "link").unwrap_or_default();
            let now = LINK_MODES.iter().find(|m| m.0 == now).map_or("bi", |m| m.0);
            let items = LINK_MODES.map(|(m, label)| format!("{}{label}", if m == now { "!" } else { "" }));
            return self.choose("link_menu", json!({}), &items)
        };
        let mode = usize::try_from(k - 1).ok().and_then(|k| LINK_MODES.get(k)).ok_or("act: no such Link mode")?.0;
        h.setting_set(SECTION, "link", if mode == "bi" { "" } else { mode });
        Ok(false)
    }

    /// these acts by their names (None: another's)
    pub(crate) fn menu_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        Some(match act {
            "mark_menu" => self.mark_menu(op),
            "slur_menu" => self.slur_menu(op),
            "flip_slur" => self.on_slur("flip slur", writes::toggle_slur_flip),
            "flip_tie" => self.flip_tie(),
            "dynamics_menu" => self.dynamics_menu(op),
            "typed_text" => self.typed_text(op),
            "add_marking" => self.add_marking(op),
            "dictionary" => self.dictionary(op),
            "credits" => self.credits(op),
            "page_setup" => self.page_setup(op),
            "engraving" => self.engraving(op),
            "page_settings" => self.page_settings(op),
            "staff_data" => self.staff_data(op),
            "midi_lane" => self.midi_lane(op),
            "lane_menu" => self.lane_menu(op),
            "close_lanes" => self.close_lanes(),
            "transposition" => self.transposition(op),
            "link_menu" => self.link_menu(op),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_markings_text_kept() {
        assert_eq!(escape("dolce | 5%_a-b.".as_bytes()), "dolce %7C 5%25_a-b.");
        assert_eq!(escape("é".as_bytes()), "%C3%A9");
        assert_eq!((trim(" \t\x0b a b \r\n"), trim("\u{a0}x")), ("a b", "\u{a0}x"), "Lua's white space only");
    }

    #[test]
    fn a_transposition_typed() {
        assert_eq!((semitones("+2"), semitones("-3"), semitones("14.0"), semitones("0x10")), (Some(2), Some(-3), Some(14), Some(16)));
        assert_eq!([semitones("2.5"), semitones("B"), semitones("1e40"), semitones("")], [None; 4]);
    }

    #[test]
    fn every_effect_has_its_name() {
        let named = |id: &str| EFFECT_LABELS[CUSTOM_EFFECTS.iter().position(|e| *e == id).unwrap()];
        assert_eq!((named("arco"), named("harmon_mute"), named("molto_vib"), named("sfz")), ("Arco / ord.", "Harmon mute", "Molto vibrato", "sfz"));
    }
}
