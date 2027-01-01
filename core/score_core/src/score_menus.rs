//! The score's right-click menus and T, K and Q's, opened and done
//! (was Score Editor.lua's PV.note_menu, PV.note_fn, PV.staff_menu,
//! PV.bar_popup, PV.barline_items, PV.bar_hotkey, PV.radial_open and what its release ran). Their items:
//! menus.rs and bars.rs. An act that opens a menu answers with it (menu_acts.rs's pick), what each of its
//! items does kept with the editor; menu_item then does the one picked (`picked`, from 1), as if its act
//! had been called. The radial menu's are kept with it while it's open (radial_view.rs), the one the
//! button was let go on being the one item left to pick.

use serde_json::{json, Value};

use crate::actions::{self, int, need, text};
use crate::bars;
use crate::desk::{Desk, Edits};
use crate::formatting;
use crate::layout::tick_at;
use crate::menus::{self, clef_items, tempo_items, Item, OnNote};
use crate::model::beat_ticks;
use crate::query;
use crate::radial::{Bounds, Menu};
use crate::ribbon::bars_label;
use crate::sel_other::Barline;
use crate::layout::Sel;
use crate::note_input;

/// what the item picked of the menu last offered does, done; its act's name with the answer (did)
pub(crate) fn picked(desk: &mut dyn Desk, op: &Value) -> Result<Value, String> {
    let acts = std::mem::take(&mut desk.act().ed.menu);
    let k = usize::try_from(need(op, "picked")? - 1).map_err(|_| "act: no item picked")?;
    let mut does = acts.into_iter().nth(k).ok_or("act: no such item in the menu")?;
    let mut r = actions::run(desk, &does)?;
    if r.get("did").is_none() { r["did"] = does["act"].take() }
    Ok(r)
}

/// a line break and a page break after bar m (0-based), each checked when it's there (where: the label's end)
fn break_items(h: &dyn score_host::Host, m: i64, where_: &str) -> Vec<Item> {
    let kind = formatting::break_after(h, m);
    [("line", "Line"), ("page", "Page")].into_iter()
        .map(|(k, name)| Item::act(format!("{name} break {where_}"), "break", json!({ "bar": m, "kind": k })).when(kind.as_deref() == Some(k.as_bytes())))
        .collect()
}

impl Edits<'_> {
    /// a menu to pick from, what each item does kept until one is picked
    pub(crate) fn offer(&mut self, items: Vec<Item>) -> Result<bool, String> {
        let (text, acts) = menus::shown(&items);
        self.desk.act().ed.menu = acts;
        self.choose("menu_item", json!({}), &[text])
    }

    /// staff si (1-based), when it has a track and clefs of its own to change: its clefs from tick on
    fn clefs_at(&mut self, si: usize, tick: i64) -> Option<Vec<Item>> {
        let s = self.desk.act().lay.staves.get(si.checked_sub(1)?)?;
        (s.track.is_some() && menus::own_clefs(&s.clef)).then(|| clef_items(si, tick, &s.clef_changes))
    }

    /// the menu of the note at place i among the noteheads (selected alone when it isn't), radial's or not
    fn on_note(&mut self, op: &Value, radial: bool) -> Result<Vec<Item>, String> {
        self.select_head(op)?;
        let notes = self.any_selected();
        let i = need(op, "i")? as usize - 1;
        let a = self.desk.act();
        let hit = a.lay.hits.get(i).ok_or("act: no such note")?;
        let ev = a.staves[hit.ev.0].ev(hit.ev.1);
        let at = |si: usize| si.checked_sub(1).and_then(|k| Some((si, a.lay.staves.get(k)?)));
        let (_, own) = at(hit.staff).ok_or("act: a note on no staff")?;
        let drawn = usize::try_from(hit.staff as i64 + ev.cross.unwrap_or(0)).ok().and_then(at).or(at(hit.staff));
        let pitch = match &hit.note {
            Sel::Note(si, r, k) => a.staves[*si].ev(*r).notes.get(*k).map(|n| n.pitch - own.shift),
            Sel::Grace(si, r, k) => a.staves[*si].ev(*r).graces.as_ref().and_then(|g| g.get(*k)).map(|g| g.pitch - own.shift),
            _ => None,
        };
        let on = OnNote { drum: pitch.zip(note_input::drums(own)), staff: hit.staff, tick: ev.tick, tie: query::ties(a.lay, a.staves, i), keyboard: own.grand_part.is_some() || own.group.is_some(),
                          notes, drawn: drawn.filter(|(_, s)| s.track.is_some()) };
        Ok(menus::note_menu(a.h, &on, radial))
    }
    /// ...the radial one opened in the core where the button was pressed (x, y; ui: the scale; bounds: the
    /// window's; ctrl, shift: its page)
    fn note_radial(&mut self, op: &Value) -> Result<(), String> {
        let (groups, acts) = menus::radial_groups(self.on_note(op, true)?);
        let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let held = |k: &str| op.get(k).is_some_and(|v| v == true);
        let b = &op["bounds"];
        let bounds = Bounds { left: num(b, "left"), top: num(b, "top"), right: num(b, "right"), bottom: num(b, "bottom") };
        let (x, y) = (num(op, "x"), num(op, "y"));
        let menu = Menu::open(groups, x, y, op.get("ui").and_then(Value::as_f64), bounds);
        self.desk.act().ed.open_radial(menu, acts, (x, y, held("ctrl"), held("shift")));
        Ok(())
    }

    /// a staff's name right-clicked (staff: 1-based; nothing with no track of its own)
    fn staff_menu(&mut self, op: &Value) -> Result<bool, String> {
        let si = need(op, "staff")?.max(0) as usize;
        let tracks = self.staff_tracks();
        let a = self.desk.act();
        let places: Vec<Option<i64>> = tracks.iter().map(|t| Some(a.h.track_value((*t)?, "IP_TRACKNUMBER")? as i64 - 1)).collect();
        if si.checked_sub(1).and_then(|k| places.get(k).copied().flatten()).is_none() { return Ok(false) }
        let items = menus::staff_menu(a.h, &a.lay.staves, &places, si, a.ed.default_staff_gap)?;
        self.offer(items)
    }

    /// A bar right-clicked (m: 0-based; x: where, layout units; staff: the one there): its time signature,
    /// tempo and key, a clef change from the nearest beat, tempo markings and its width, over the selected
    /// bars when it's one of them; in page mode its breaks and formatting
    fn bar_menu(&mut self, op: &Value) -> Result<bool, String> {
        let (m, si) = (need(op, "m")?, need(op, "staff")?);
        let x = op.get("x").and_then(Value::as_f64).ok_or("act: no x")?;
        let a = self.desk.act();
        let mut items = bars::bar_items(a.h, m)?;
        let at = usize::try_from(m).ok().and_then(|i| {
            let (ml, &(start, len)) = (a.lay.measures.get(i)?, a.lay.mticks.get(i)?);
            let beat = beat_ticks(ml.num, ml.den);              // (compound time: dotted-quarter beats, B50)
            let b = ((tick_at(&a.lay.timemap, x) - start as f64) / beat as f64 + 0.5).floor().min((len / beat - 1) as f64).max(0.0) as i64;
            Some((b, start + b * beat))
        });
        if let Some((b, tick)) = at {
            if let Some(clefs) = self.clefs_at(si.max(0) as usize, tick) {
                items.extend([Item::line(), Item::sub(format!("Clef from beat {} of bar {}", b + 1, m + 1), clefs)]);
            }
        }
        let passage = self.desk.act().passage().filter(|r| m >= r.m1 && m <= r.m2);
        if passage.is_some() || at.is_some() {
            let on = passage.is_none().then_some(m);
            let notes = on.is_none() && self.any_selected();
            items.push(Item::sub("Tempo (rit., accel., a tempo...)", tempo_items(on, notes)));
        }
        let (m1, m2) = passage.map_or((m, m), |r| (r.m1, r.m2));
        let bars = || json!({ "m1": m1, "m2": m2 });
        let one = m1 == m2 && crate::unmeasured::at(self.desk.act().h, m1).is_some();
        items.push(Item::act(if m1 == m2 { "Unmeasured (no time signature)".to_string() } else { format!("One unmeasured bar ({})", bars_label(m1, m2)) }, "unmeasured", bars()).when(one));
        items.push(crate::repeats::items(self.desk.act().h, m1, m2));
        let width = |label: &str, by: f64| Item::act(label, "bar_width", json!({ "m1": m1, "m2": m2, "by": by }));
        items.push(Item::sub("Bar width", vec![width("Wider\tAlt+Right", 1.1), width("Narrower\tAlt+Left", 1.0 / 1.1),
                                               Item::act("As the score spaces it", "bar_width", bars())]));
        // (in a part: a cue over the bars, on the selected staves or the one there)
        let (s1, s2) = passage.map_or((si.max(1) as usize, si.max(1) as usize), |r| (r.s1, r.s2));
        items.extend(crate::cues::items(self.desk.act().h, s1, s2, m1, m2));
        let a = self.desk.act();
        if a.ed.page && a.ed.focus.is_none() {     // (Focus on staves: its lines laid out without the formatting)
            items.extend(break_items(a.h, m, "after this bar"));
            let named = bars_label(m1, m2);
            items.push(Item::act(format!("Make into system ({named})"), "make_system", bars()).when(formatting::is_system(a.h, a.lay, m1, m2)));
            items.push(Item::act(format!("Make into page ({named})"), "make_page", bars()).when(formatting::is_page(a.h, a.lay, m1, m2)));
            items.push(Item::act(format!("Clear formatting ({named})"), "clear", bars()));
            items.push(Item::act("Hide empty staves (this line)", "hide_staves", json!({ "m1": m1, "m2": m2, "staff": si })));
            // (the instruments its line hides now)
            if let Some((k, hidden)) = formatting::hidden_at(a.lay, a.pages, m).filter(|(_, l)| !l.is_empty()) {
                let show = hidden.into_iter().map(|x| Item::act(x.name, "show_staff", json!({ "line": k + 1, "first": x.first, "last": x.last }))).collect();
                items.push(Item::sub("Show a hidden staff (this line)", show));
            }
        }
        self.offer(items)
    }

    /// the clefs just before the bar after a barline (none: no bar there, or a staff with none to change)
    fn clefs_after(&mut self, b: &Barline) -> Option<Vec<Item>> {
        let (start, _) = *self.desk.act().lay.mticks.get(b.m as usize + 1)?;
        self.clefs_at(b.staff as usize, start)
    }
    /// a barline right-clicked (m: the bar it ends, 0-based; staff), then selected: a time or key signature
    /// at the next bar, a clef change just before it, its bar's width; on the pages, a line or page break
    /// there (the bar's menu's, after the bar it ends; the score's last: none, no bar after it)
    fn barline_menu(&mut self, op: &Value) -> Result<bool, String> {
        let b = Barline { m: need(op, "m")? as f64, staff: need(op, "staff")? as f64 };
        let a = self.desk.act();
        a.ed.select_barline(Some(b.clone()))?;
        let next = b.m as i64 + 1;
        let mut items = vec![];
        // (a repeat's: its sign's own first)
        if let Some(i) = int(op, "i").and_then(|i| usize::try_from(i).ok()) {
            a.ed.select_mark(a.lay, Some(i))?;
            if let Some(m) = a.lay.marks.get(i - 1) { items = crate::repeats::sign_items(a.h, m); items.push(Item::line()) }
        }
        if a.lay.mticks.get(next as usize).is_some() {
            items.extend([bars::time_item(a.h, next)?, bars::key_item(a.h, next)]);
            if let Some(clefs) = self.clefs_after(&b) { items.push(Item::sub(format!("Clef change before bar {}", next + 1), clefs)) }
        }
        items.push(crate::repeats::items(self.desk.act().h, next - 1, next - 1));
        items.push(Item::act(format!("Bar {next} as the score spaces it"), "bar_width", json!({ "m1": next - 1, "m2": next - 1 })));
        let a = self.desk.act();
        if a.ed.page && a.ed.focus.is_none() && a.lay.mticks.get(next as usize).is_some() {
            items.push(Item::line());
            items.extend(break_items(a.h, b.m as i64, "at this barline"));
        }
        self.offer(items)
    }

    /// the bar (0-based) of the first selected note, else of the edit cursor
    fn current_bar(&mut self) -> Option<i64> {
        let takes = self.takes();
        let first = self.selected(&takes).first().map(|n| n.qs);
        let h = self.desk.act().h;
        let q = match first { Some(q) => q, None => h.time_qn(h.edit_cursor()?)? };
        Some(h.qn_measure(q + 1e-9)?.0 as i64 - 1)
    }
    /// T, K and Q (kind: time, key, clef; tempo, which no key opens now): the bar's menus as its right-click has
    /// them, for the selected bars (tempo), else the first selected note's bar, else the edit cursor's; the bar
    /// after a selected barline (time, key, clef). Q's clefs: from the selected note, else the selected bars'
    /// start, on that staff
    fn bar_hotkey(&mut self, op: &Value) -> Result<bool, String> {
        let kind = text(op, "kind").unwrap_or("");
        let barline = self.desk.act().ed.others.barline.clone();
        let items = match (kind, &barline) {
            ("tempo", _) => {
                let (bars, m) = (self.desk.act().passage().is_some(), self.current_bar());
                let on = m.filter(|&m| !bars && usize::try_from(m).is_ok_and(|m| m < self.desk.act().lay.mticks.len()));
                if !bars && on.is_none() { return Ok(false) }
                let notes = bars && self.any_selected();
                tempo_items(on, notes)
            }
            ("time" | "key", _) => {
                let Some(m) = (match &barline { Some(b) => Some(b.m as i64 + 1), None => self.current_bar() }) else { return Ok(false) };
                let h = self.desk.act().h;
                if kind == "time" { bars::times(h, m)? } else { bars::keys(h, m) }
            }
            ("clef", Some(b)) => { let Some(items) = self.clefs_after(b) else { return Ok(false) }; items }
            ("clef", None) => {
                let at = match self.first_drawn() {
                    Some(at) => Some(at),
                    None => { let a = self.desk.act(); a.passage().and_then(|r| Some((r.s1, a.lay.mticks.get(r.m1 as usize)?.0))) }
                };
                let Some(items) = at.and_then(|(si, tick)| self.clefs_at(si, tick)) else {
                    self.desk.act().say("Q (clef): select a note or a bar first.");
                    return Ok(false);
                };
                items
            }
            _ => return Err(format!("act: no menu for {kind:?}")),
        };
        self.offer(items)
    }

    /// these acts by their names (None: another's); nothing done with no score shown
    pub(crate) fn score_menu_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        if !matches!(act, "note_menu" | "note_radial" | "staff_menu" | "bar_menu" | "barline_menu" | "bar_hotkey") { return None }
        if !self.desk.act().shown { return Some(Ok(false)) }
        Some(match act {
            "note_menu" => self.on_note(op, false).and_then(|items| self.offer(items)),
            "note_radial" => self.note_radial(op).map(|_| false),
            "staff_menu" => self.staff_menu(op),
            "bar_menu" => self.bar_menu(op),
            "barline_menu" => self.barline_menu(op),
            _ => self.bar_hotkey(op),
        })
    }
}
