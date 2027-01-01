//! The user's own keys for the shortcuts (shortcuts.rs's table). Each key of a row, as its `keys` lists them (a
//! comma between two: a slot), can be given another key, and the user's setting `shortcuts` keeps them, by row and
//! slot: { "steps:Up": "Ctrl+J" }. The key given does what the slot's own would do in the editor's state, wherever
//! that is the row's act. The slot's own key then does nothing there, but still does what other rows give it
//! (X still turns a slur over when only Flip stems' X was moved). A row of a range of keys (A–G, 1–7...) keeps
//! its keys. The Keyboard shortcuts panel (shortcuts_panel.rs) sets them.
//!
//! A key is named as the table names it: its modifiers (Ctrl, Alt, Shift, in that order) then the key ("Ctrl+Shift+J",
//! "Alt+Left", "Esc", "+"). Combo is a key so named, and the press (as gfx.getchar gives it, with gfx.mouse_cap's
//! modifiers) that is it.

use std::collections::BTreeMap;

use score_host::Host;
use serde_json::{json, Map, Value};

use crate::editor::SECTION;
use crate::keys::{self, Key, State};
use crate::shortcuts::{Shortcut, When, SHORTCUTS};

/// the setting the user's keys are kept in (SECTION's)
pub const SETTING: &str = "shortcuts";

const CTRL: i64 = 4;
const SHIFT: i64 = 8;
const ALT: i64 = 16;
/// a unicode character, as gfx.getchar gives it: 'u' << 24 with its code
const UNICODE: i64 = 0x7500_0000;

/// the keys gfx.getchar names with letters (its code: their bytes, 'up' 30064), and how the table names them
const NAMED: &[(&str, &str)] = &[
    ("up", "Up"), ("down", "Down"), ("left", "Left"), ("rght", "Right"), ("home", "Home"), ("end", "End"),
    ("pgup", "Page Up"), ("pgdn", "Page Down"), ("del", "Delete"), ("ins", "Insert"),
    ("f1", "F1"), ("f2", "F2"), ("f3", "F3"), ("f4", "F4"), ("f5", "F5"), ("f6", "F6"), ("f7", "F7"), ("f8", "F8"),
    ("f9", "F9"), ("f10", "F10"), ("f11", "F11"), ("f12", "F12"),
];
/// the keys of one character that type nothing, and their names
const PLAIN: &[(i64, &str)] = &[(8, "Backspace"), (9, "Tab"), (13, "Enter"), (27, "Esc"), (32, "Space")];

/// a code of gfx.getchar's from its letters ('up': 30064)
fn code_of(s: &str) -> i64 { s.bytes().fold(0, |a, b| a * 256 + b as i64) }

/// a key with its modifiers. key: a letter (uppercase), a digit, a character, a key's name (NAMED's, PLAIN's), or
/// `#` and a code there's no name for. Shift is kept with a letter, a digit or a named key, not with a
/// character, which says it itself (+ is Shift and = on most keyboards)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Combo { pub key: String, pub ctrl: bool, pub alt: bool, pub shift: bool }

impl Combo {
    /// a key that keeps Shift (a letter, a digit, a named key)
    fn shifts(key: &str) -> bool {
        let mut cs = key.chars();
        match (cs.next(), cs.next()) {
            (Some(c), None) => c.is_ascii_alphanumeric(),
            (Some(_), Some(_)) => true,
            _ => false,
        }
    }
    fn new(key: String, ctrl: bool, alt: bool, shift: bool) -> Combo {
        let shift = shift && Combo::shifts(&key);
        Combo { key, ctrl, alt, shift }
    }

    /// a key as the table names it ("Ctrl+Shift+J"), none if it isn't one
    pub fn parse(name: &str) -> Option<Combo> {
        let (mut rest, mut ctrl, mut alt, mut shift) = (name.trim(), false, false, false);
        loop {
            let (flag, tail) = if let Some(t) = rest.strip_prefix("Ctrl+") { (&mut ctrl, t) }
                else if let Some(t) = rest.strip_prefix("Alt+") { (&mut alt, t) }
                else if let Some(t) = rest.strip_prefix("Shift+") { (&mut shift, t) }
                else { break };
            if tail.is_empty() { break }                    // ("Ctrl+": no key)
            *flag = true;
            rest = tail;
        }
        let mut cs = rest.chars();
        let key = match (cs.next(), cs.next()) {
            (None, _) => return None,
            (Some(c), None) if c.is_ascii_alphabetic() => c.to_ascii_uppercase().to_string(),
            (Some(c), None) if !c.is_control() && !c.is_whitespace() => c.to_string(),
            _ if PLAIN.iter().any(|(_, n)| *n == rest) || NAMED.iter().any(|(_, n)| *n == rest) => rest.to_owned(),
            _ if rest.strip_prefix('#').is_some_and(|d| d.parse::<u32>().is_ok()) => rest.to_owned(),
            _ => return None,
        };
        Some(Combo::new(key, ctrl, alt, shift))
    }

    /// its name, as the table names a key
    pub fn name(&self) -> String {
        let mut s = String::new();
        if self.ctrl { s += "Ctrl+" }
        if self.alt { s += "Alt+" }
        if self.shift { s += "Shift+" }
        s + &self.key
    }

    /// the key pressed (c: gfx.getchar's code, cap: gfx.mouse_cap's modifiers), none if it's no key (nothing typed)
    pub fn of_press(c: i64, cap: i64) -> Option<Combo> {
        let (ctrl, shift, alt) = (cap & CTRL != 0, cap & SHIFT != 0, cap & ALT != 0);
        let with = |key: String| Some(Combo::new(key, ctrl, alt, shift));
        if (UNICODE..UNICODE + 0x0100_0000).contains(&c) {
            let ch = char::from_u32((c - UNICODE) as u32)?;
            if ch.is_ascii_alphabetic() { return with(ch.to_ascii_uppercase().to_string()) }
            return if ch.is_control() || ch.is_whitespace() { None } else { with(ch.to_string()) };
        }
        // (Ctrl with a letter: its place in the alphabet, Ctrl+A 1; Alt with one, on macOS: 256 past it)
        if ctrl && (1..=26).contains(&c) { return with(((b'A' + (c - 1) as u8) as char).to_string()) }
        let c = if alt && (257..=511).contains(&c) { c - 256 } else { c };
        if let Some((_, n)) = PLAIN.iter().find(|(k, _)| *k == c) { return with((*n).into()) }
        match c {
            65..=90 | 97..=122 => with(((c as u8).to_ascii_uppercase() as char).to_string()),
            33..=126 | 160..=255 => with((c as u8 as char).to_string()),
            _ if c >= 256 => match NAMED.iter().find(|(k, _)| code_of(k) == c) {
                Some((_, n)) => with((*n).into()),
                None => with(format!("#{c}")),
            },
            _ => None,
        }
    }

    /// ...and the press that is it, as gfx.getchar gives it
    pub fn press(&self) -> Option<(i64, i64)> {
        let cap = if self.ctrl { CTRL } else { 0 } | if self.shift { SHIFT } else { 0 } | if self.alt { ALT } else { 0 };
        let k = self.key.as_str();
        if let Some((c, _)) = PLAIN.iter().find(|(_, n)| *n == k) { return Some((*c, cap)) }
        if let Some((code, _)) = NAMED.iter().find(|(_, n)| *n == k) { return Some((code_of(code), cap)) }
        if let Some(d) = k.strip_prefix('#') { return Some((d.parse().ok()?, cap)) }
        let mut cs = k.chars();
        let (ch, None) = (cs.next()?, cs.next()) else { return None };
        let c = if ch.is_ascii_uppercase() {
            let u = ch as i64;
            if self.ctrl { u - 64 } else if self.alt { u + 256 } else if self.shift { u } else { u + 32 }
        } else if (ch as u32) < 256 { ch as i64 } else { UNICODE + ch as i64 };
        Some((c, cap))
    }
}

/// a row's slots: each of its keys, as its `keys` names them (none: a range of keys, which can't be moved)
pub fn slots(s: &Shortcut) -> Vec<&'static str> {
    if s.keys.contains('–') { return vec![] }
    s.keys.split(", ").collect()
}

/// a slot, as the setting keeps it: its row's id and its own key's name
fn slot_key(id: &str, slot: &str) -> String { format!("{id}:{slot}") }

/// the states the editor can be in, one of each kind (When's), for what a key would do there
pub fn states() -> Vec<State> {
    use When::*;
    [Editing, Input, Nothing, Notes, Bars, Mark("slur"), Mark("tie"), Mark("artic"), Mark("clef"), Mark("rest"), Mark("dyn"), Marks,
     Break, Rubato, RubatoResult, Said, Always].into_iter().map(When::state).collect()
}

/// the user's keys, by slot: those that aren't the slot's own
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bindings { map: BTreeMap<String, Combo> }

impl Bindings {
    /// as the setting has them (what isn't a slot of the table's, or a key, is left out)
    pub fn from_text(text: &str) -> Bindings {
        let mut b = Bindings::default();
        let Ok(Value::Object(m)) = serde_json::from_str::<Value>(text) else { return b };
        for s in SHORTCUTS {
            for slot in slots(s) {
                if let Some(c) = m.get(&slot_key(s.id, slot)).and_then(Value::as_str).and_then(Combo::parse) { b.set(s.id, slot, c) }
            }
        }
        b
    }
    /// ...and as it keeps them
    pub fn text(&self) -> String {
        let m: Map<String, Value> = self.map.iter().map(|(k, c)| (k.clone(), json!(c.name()))).collect();
        Value::Object(m).to_string()
    }
    /// the user's, as saved
    pub fn load(h: &dyn Host) -> Bindings { h.setting_get(SECTION, SETTING).map_or_else(Bindings::default, |t| Bindings::from_text(&t)) }
    /// ...saved as theirs
    pub fn save(&self, h: &dyn Host) { h.setting_set(SECTION, SETTING, &self.text()); }

    pub fn is_empty(&self) -> bool { self.map.is_empty() }
    /// the key given a slot (none: its own)
    pub fn get(&self, id: &str, slot: &str) -> Option<&Combo> { self.map.get(&slot_key(id, slot)) }
    /// a slot's key now
    pub fn key(&self, id: &str, slot: &str) -> Option<Combo> { self.get(id, slot).cloned().or_else(|| Combo::parse(slot)) }
    /// a slot given a key (its own: back to it)
    pub fn set(&mut self, id: &str, slot: &str, c: Combo) {
        if Combo::parse(slot).as_ref() == Some(&c) { self.map.remove(&slot_key(id, slot)); } else { self.map.insert(slot_key(id, slot), c); }
    }
    /// a row's keys back to its own
    pub fn reset(&mut self, id: &str) { self.map.retain(|k, _| k.split_once(':').map(|(i, _)| i) != Some(id)) }
    pub fn reset_all(&mut self) { self.map.clear() }
    /// whether a row has a key of the user's
    pub fn changed(&self, id: &str) -> bool { self.map.keys().any(|k| k.split_once(':').map(|(i, _)| i) == Some(id)) }

    /// a row's keys as the menus and the panel name them: each slot's now (a range: as the table has it)
    pub fn keys(&self, s: &Shortcut) -> String {
        let sl = slots(s);
        if sl.is_empty() { return s.keys.to_owned() }
        sl.iter().map(|slot| self.key(s.id, slot).map_or_else(|| (*slot).to_owned(), |c| c.name())).collect::<Vec<_>>().join(", ")
    }
    /// ...by its id
    pub fn keys_of(&self, id: &str) -> Option<String> { SHORTCUTS.iter().find(|s| s.id == id).map(|s| self.keys(s)) }

    /// what a key does (keys.rs's decide, with the user's keys): a key given a slot, what the slot's own does there
    /// when it's the row's act; a slot's own key, given another, nothing where it would do the row's act
    pub fn decide(&self, c: i64, cap: i64, st: &State) -> Key {
        let own = keys::decide(c, cap, st);
        if self.map.is_empty() { return own }
        let Some(pressed) = Combo::of_press(c, cap) else { return own };
        for s in SHORTCUTS {
            for slot in slots(s) {
                if self.get(s.id, slot) != Some(&pressed) { continue }
                let Some((c0, cap0)) = Combo::parse(slot).and_then(|d| d.press()) else { continue };
                let k = keys::decide(c0, cap0, st);
                if k.act[0] == s.act { return k }
            }
        }
        let moved = SHORTCUTS.iter().any(|s| s.act == own.act[0] && slots(s).iter().any(|slot| {
            self.get(s.id, slot).is_some() && Combo::parse(slot).as_ref() == Some(&pressed)
        }));
        if moved { Key { act: json!(["none"]), reset: false, early: false, ..own } } else { own }
    }

    /// what a key, given a row's slot, takes over from another row: the rows it did something else for, in a state
    /// where the slot does the row's act (none: nothing there)
    pub fn takes_from(&self, id: &str, slot: &str, c: &Combo) -> Vec<&'static Shortcut> {
        let (Some(row), Some((c0, cap0)), Some((c1, cap1))) = (SHORTCUTS.iter().find(|s| s.id == id), Combo::parse(slot).and_then(|d| d.press()), c.press())
        else { return vec![] };
        let mut without = self.clone();
        without.map.remove(&slot_key(id, slot));
        let mut out: Vec<&'static Shortcut> = Vec::new();
        for st in states() {
            if keys::decide(c0, cap0, &st).act[0] != row.act { continue }
            let did = without.decide(c1, cap1, &st).act;
            let name = did[0].as_str().unwrap_or("none");
            if name == "none" || name == row.act { continue }
            // (the row whose key it is: one of its slots has it now, and does that act)
            let other = SHORTCUTS.iter().filter(|s| s.id != id && s.act == name)
                .find(|s| slots(s).iter().any(|sl| without.key(s.id, sl).as_ref() == Some(c)))
                .or_else(|| SHORTCUTS.iter().find(|s| s.id != id && s.act == name));
            if let Some(o) = other { if !out.iter().any(|x| x.id == o.id) { out.push(o) } }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{KEY_DELETE, KEY_DOWN, KEY_LEFT, KEY_UP};

    fn combo(name: &str) -> Combo { Combo::parse(name).unwrap_or_else(|| panic!("{name}")) }
    fn act(b: &Bindings, c: i64, cap: i64, w: When) -> Value { b.decide(c, cap, &w.state()).act }

    #[test]
    fn names_and_presses() {
        for name in ["Ctrl+Shift+J", "Alt+Left", "Esc", "+", "Ctrl++", "Shift+H", "Ctrl+Alt+1", "Page Up", "F5", "#4242", "é", "Space", "/"] {
            let c = combo(name);
            assert_eq!(c.name(), name);
            let (k, cap) = c.press().unwrap();
            assert_eq!(Combo::of_press(k, cap).as_ref(), Some(&c), "{name}: {k} {cap}");
        }
        assert_eq!(combo("j").name(), "J", "a letter: uppercase");
        assert_eq!(combo("Alt+Shift+Ctrl+x").name(), "Ctrl+Alt+Shift+X");
        assert_eq!(combo("Shift++").name(), "+", "a character says Shift itself");
        for no in ["", "Ctrl+", "Nope", "#x", "Ctrl+Shift"] { assert_eq!(Combo::parse(no), None, "{no:?}") }
        // (gfx's codes: Ctrl+C 3, Shift+H 72, Up 30064, Delete 'del', macOS's Option+A 321, a unicode character)
        assert_eq!(Combo::of_press(3, CTRL).unwrap().name(), "Ctrl+C");
        assert_eq!(Combo::of_press(8, CTRL | SHIFT).unwrap().name(), "Ctrl+Shift+H");
        assert_eq!(Combo::of_press(8, 0).unwrap().name(), "Backspace");
        assert_eq!(Combo::of_press(72, SHIFT).unwrap().name(), "Shift+H");
        assert_eq!(Combo::of_press(104, 0).unwrap().name(), "H");
        assert_eq!(Combo::of_press(KEY_UP, SHIFT).unwrap().name(), "Shift+Up");
        assert_eq!(Combo::of_press(KEY_DELETE, 0).unwrap().name(), "Delete");
        assert_eq!(Combo::of_press(321, ALT).unwrap().name(), "Alt+A");
        assert_eq!(Combo::of_press(43, SHIFT).unwrap().name(), "+");
        assert_eq!(Combo::of_press(UNICODE + 0x20AC, 0).unwrap().name(), "€");
        assert_eq!(Combo::of_press(0, 0), None);
    }

    #[test]
    fn every_slot_is_a_key_that_does_its_rows_act() {
        let mut n = 0;
        for s in SHORTCUTS {
            for slot in slots(s) {
                let (c, cap) = combo(slot).press().unwrap_or_else(|| panic!("{}: {slot}", s.id));
                assert_eq!(keys::decide(c, cap, &s.when.state()).act[0], json!(s.act), "{}: {slot}", s.id);
                n += 1;
            }
        }
        assert!(n > SHORTCUTS.len());
    }

    #[test]
    fn a_key_given_and_the_one_it_replaces() {
        let mut b = Bindings::default();
        b.set("slur", "S", combo("J"));
        assert_eq!(act(&b, b'j' as i64, 0, When::Notes), json!(["slur"]));
        assert_eq!(act(&b, b's' as i64, 0, When::Notes), json!(["none"]), "S no longer slurs");
        assert_eq!(act(&b, b'j' as i64, 0, When::Input), json!(["slur"]), "in note input too");
        // (X: only Flip stems' moved; it still turns a slur over)
        b.set("flip_stems", "X", combo("Ctrl+Shift+F"));
        assert_eq!(act(&b, b'x' as i64, 0, When::Notes), json!(["none"]));
        assert_eq!(act(&b, b'x' as i64, 0, When::Mark("slur")), json!(["flip_slur"]));
        assert_eq!(act(&b, 6, CTRL | SHIFT, When::Notes), json!(["flip_stems"]));
        // (one of two: Down moved, Up as it was; the act's arguments are the slot's)
        b.set("steps", "Down", combo("Alt+J"));
        assert_eq!(act(&b, 256 + b'J' as i64, ALT, When::Notes), json!(["steps", -1]));
        assert_eq!(act(&b, KEY_UP, 0, When::Notes), json!(["steps", 1]));
        assert_eq!(act(&b, KEY_DOWN, 0, When::Notes), json!(["none"]));
        assert_eq!(act(&b, KEY_DOWN, 0, When::Nothing), json!(["scroll", 0, 4]), "Down still scrolls");
        // (two swapped)
        let mut sw = Bindings::default();
        sw.set("copy", "Ctrl+C", combo("Ctrl+X"));
        sw.set("cut", "Ctrl+X", combo("Ctrl+C"));
        assert_eq!((act(&sw, 3, CTRL, When::Notes), act(&sw, 24, CTRL, When::Notes)), (json!(["cut"]), json!(["copy"])));
        // (where the slot doesn't do the row's act, the key given does what it did)
        let mut l = Bindings::default();
        l.set("caret", "Left", combo("J"));
        assert_eq!(act(&l, b'j' as i64, 0, When::Input), json!(["caret", -1]));
        assert_eq!(act(&l, KEY_LEFT, 0, When::Notes), json!(["move_selection", -1]));
    }

    #[test]
    fn saved_and_read() {
        let mut b = Bindings::default();
        b.set("slur", "S", combo("J"));
        b.set("steps", "Up", combo("Ctrl+Shift+K"));
        b.set("copy", "Ctrl+C", combo("Ctrl+C"));
        assert_eq!(Bindings::from_text(&b.text()), b);
        assert!(b.changed("steps") && !b.changed("copy"), "a slot given its own key: as it was");
        assert_eq!(b.keys_of("steps").unwrap(), "Ctrl+Shift+K, Down");
        assert_eq!(b.keys_of("letter").unwrap(), "A–G");
        b.reset("steps");
        assert!(!b.changed("steps") && b.changed("slur"));
        let read = Bindings::from_text(r#"{ "slur:S": "J", "letter:A–G": "K", "nope:X": "J", "copy:Ctrl+C": "No such key" }"#);
        assert_eq!(read.text(), r#"{"slur:S":"J"}"#, "what isn't a slot or a key: left out");
        assert!(Bindings::from_text("not json").is_empty());
    }

    #[test]
    fn what_a_key_takes_over() {
        let b = Bindings::default();
        let names = |v: Vec<&Shortcut>| v.iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(names(b.takes_from("slur", "S", &combo("X"))), ["flip_stems", "flip_slur", "flip_tie", "flip_articulations"]);
        assert_eq!(names(b.takes_from("go_to_bar", "Ctrl+G", &combo("Ctrl+J"))), Vec::<&str>::new());
        assert_eq!(names(b.takes_from("copy", "Ctrl+C", &combo("Ctrl+V"))), ["paste"]);
    }
}
