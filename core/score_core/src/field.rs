//! A text field typed into in the view (Score Editor.lua's dialogs, PV.input: docs/HOSTS.md phase
//! 5 step 1, in place of REAPER's GetUserInputs; drawn by the editor, so the same in any host and on
//! any platform): what a key does to the field. The Lua gives the field's text (its UTF-8 as hex),
//! its caret and the selection's other end (the anchor; the same as the caret when nothing is
//! selected), both counted in characters, and the key (gfx.getchar's code: a character, a special
//! key's name as a number, or 'u' << 24 + a unicode character's code) with the modifiers held
//! (gfx.mouse_cap: 4 Ctrl, 8 Shift, 16 Alt). The answer: the text, the caret, the anchor, and what
//! the dialog does: "edit" (the field changed, or its caret moved), "ok" (Enter), "cancel" (Esc),
//! "next" / "prev" (Tab / Shift+Tab: the next or the previous field), "none" (a key a field doesn't
//! take); and the clipboard's: "copy" (Ctrl+C, Ctrl+Insert) and "cut" (Ctrl+X, Shift+Delete), with the
//! text copied (`copied`) for the Lua to put on the clipboard, "paste" (Ctrl+V, Shift+Insert), the
//! field unchanged: the Lua reads the clipboard (the score view's extension, the host's) and gives
//! its text to op "paste", which puts it in place of the selection on one line.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::keys::{KEY_DELETE, KEY_HOME, KEY_LEFT, KEY_RIGHT};
use crate::profiles::{self, Value as V};

pub const KEY_END: i64 = 6647396;               // ('end')
pub const KEY_INSERT: i64 = 6909555;            // ('ins')
const UNICODE: std::ops::Range<i64> = 0x75000000..0x76000000;   // ('u' << 24: a unicode character)

/// a field: its characters, the caret and the selection's other end (in characters)
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub text: Vec<char>,
    pub caret: usize,
    pub anchor: usize,
}

impl Field {
    pub fn new(text: &str, caret: usize, anchor: usize) -> Field {
        let text: Vec<char> = text.chars().collect();
        let n = text.len();
        Field { text, caret: caret.min(n), anchor: anchor.min(n) }
    }
    fn selection(&self) -> (usize, usize) { (self.caret.min(self.anchor), self.caret.max(self.anchor)) }
    fn selected(&self) -> bool { self.caret != self.anchor }
    fn remove_selection(&mut self) {
        let (a, b) = self.selection();
        self.text.drain(a..b);
        self.caret = a;
        self.anchor = a;
    }
    /// s typed (or pasted) at the caret, in place of the selection
    pub fn insert(&mut self, s: &str) {
        if self.selected() { self.remove_selection() }
        for ch in s.chars() {
            self.text.insert(self.caret, ch);
            self.caret += 1;
        }
        self.anchor = self.caret;
    }
    /// the start of the word before `at` (Ctrl+Left), the start of the next one after it (Ctrl+Right)
    fn word_left(&self, at: usize) -> usize {
        let mut i = at;
        while i > 0 && self.text[i - 1].is_whitespace() { i -= 1 }
        while i > 0 && !self.text[i - 1].is_whitespace() { i -= 1 }
        i
    }
    fn word_right(&self, at: usize) -> usize {
        let n = self.text.len();
        let mut i = at;
        while i < n && !self.text[i].is_whitespace() { i += 1 }
        while i < n && self.text[i].is_whitespace() { i += 1 }
        i
    }
    pub fn string(&self) -> String { self.text.iter().collect() }
    fn selected_text(&self) -> String {
        let (a, b) = self.selection();
        self.text[a..b].iter().collect()
    }
    /// the clipboard's text pasted in place of the selection, on one line: its line breaks and tabs
    /// as spaces (a break of two characters as one), its other controls left out
    pub fn paste(&mut self, s: &str) {
        let one_line: String = s.replace("\r\n", " ").chars()
            .filter_map(|ch| match ch { '\r' | '\n' | '\t' => Some(' '), c if c.is_control() => None, c => Some(c) })
            .collect();
        self.insert(&one_line);
    }
}

/// the character a key types: a printable one (ASCII, Latin-1 above its controls, or a unicode
/// character), not a control (Ctrl+letters), nor a special key (whose names as numbers, 'up', 'f1'...,
/// would read as characters above 255)
fn typed(c: i64) -> Option<char> {
    let code = if UNICODE.contains(&c) { c - UNICODE.start } else if (32..=126).contains(&c) || (160..=255).contains(&c) { c } else { return None };
    if code < 32 || (127..160).contains(&code) { return None }
    char::from_u32(code as u32)
}

/// What key c (with the modifiers cap) does to the field: the act, and the text copied (copy, cut)
pub fn key(f: &mut Field, c: i64, cap: i64) -> (&'static str, Option<String>) {
    let (ctrl, shift, alt) = (cap & 4 == 4, cap & 8 == 8, cap & 16 == 16);
    // (a letter with Ctrl (Cmd) as its control character, as Windows gives it, in case a host gives the
    // letter; Ctrl+Alt is AltGr, which types)
    let c = if ctrl && !alt && ((65..=90).contains(&c) || (97..=122).contains(&c)) { c & 31 } else { c };
    let copy = |f: &Field| if f.selected() { ("copy", Some(f.selected_text())) } else { ("none", None) };
    let cut = |f: &mut Field| if f.selected() {
        let t = f.selected_text();
        f.remove_selection();
        ("cut", Some(t))
    } else { ("none", None) };
    match c {
        3 if ctrl => return copy(f),
        24 if ctrl => return cut(f),
        22 if ctrl => return ("paste", None),
        KEY_INSERT if ctrl && !shift => return copy(f),
        KEY_INSERT if shift && !ctrl => return ("paste", None),
        KEY_DELETE if shift && !ctrl && f.selected() => return cut(f),
        _ => {}
    }
    (edit(f, c, ctrl && !alt, ctrl, shift), None)
}

fn edit(f: &mut Field, c: i64, ctrl_only: bool, ctrl: bool, shift: bool) -> &'static str {
    let n = f.text.len();
    let go = |f: &mut Field, at: usize| {
        f.caret = at;
        if !shift { f.anchor = at }
        "edit"
    };
    match c {
        13 => "ok",
        27 => "cancel",
        9 => if shift { "prev" } else { "next" },
        8 => {                                               // Backspace
            if f.selected() { f.remove_selection() }
            else if f.caret > 0 { f.caret -= 1; f.text.remove(f.caret); f.anchor = f.caret }
            else { return "none" }
            "edit"
        }
        KEY_DELETE => {
            if f.selected() { f.remove_selection() }
            else if f.caret < n { f.text.remove(f.caret); f.anchor = f.caret }
            else { return "none" }
            "edit"
        }
        KEY_LEFT => {
            let at = if ctrl { f.word_left(f.caret) } else if !shift && f.selected() { f.selection().0 } else { f.caret.saturating_sub(1) };
            go(f, at)
        }
        KEY_RIGHT => {
            let at = if ctrl { f.word_right(f.caret) } else if !shift && f.selected() { f.selection().1 } else { (f.caret + 1).min(n) };
            go(f, at)
        }
        KEY_HOME => go(f, 0),
        KEY_END => go(f, n),
        1 if ctrl => { f.anchor = 0; f.caret = n; "edit" }   // Ctrl+A: all of it
        _ if ctrl_only => "none",                           // (Ctrl+a digit, a sign: nothing typed)
        _ => match typed(c) {
            Some(ch) => { f.insert(&ch.to_string()); "edit" }
            None => "none",
        },
    }
}

/// bytes sent as hex (a field can hold any text)
pub fn unhex(t: &str) -> Result<String, String> {
    let b = t.as_bytes();
    if b.len() % 2 != 0 { return Err("field: odd hex".into()) }
    let bytes = b.chunks(2).map(|p| std::str::from_utf8(p).ok().and_then(|p| u8::from_str_radix(p, 16).ok()).ok_or_else(|| "field: bad hex".to_string()))
        .collect::<Result<Vec<u8>, String>>()?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn num(op: &Value, k: &str) -> i64 {
    op.get(k).and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))).unwrap_or(0)
}

/// The field (op key: text as hex, caret, anchor, c, cap; op paste: text, caret, anchor and paste as
/// hex): a Lua chunk with { text, caret, anchor, act, copied }
pub fn run(op: &Value) -> Result<String, String> {
    let what = op.get("op").and_then(Value::as_str).ok_or("field: no op")?;
    let text = unhex(op.get("text").and_then(Value::as_str).unwrap_or(""))?;
    let mut f = Field::new(&text, num(op, "caret").max(0) as usize, num(op, "anchor").max(0) as usize);
    let (a, copied) = match what {
        "key" => key(&mut f, num(op, "c"), num(op, "cap")),
        "paste" => {
            f.paste(&unhex(op.get("paste").and_then(Value::as_str).unwrap_or(""))?);
            ("edit", None)
        }
        other => return Err(format!("field: no op {other:?}")),
    };
    let mut m: BTreeMap<Vec<u8>, V> = [("text", V::Str(f.string().into_bytes())), ("caret", V::Int(f.caret as i64)),
                                        ("anchor", V::Int(f.anchor as i64)), ("act", V::Str(a.as_bytes().to_vec()))]
        .into_iter().map(|(k, v)| (k.as_bytes().to_vec(), v)).collect();
    if let Some(c) = copied { m.insert(b"copied".to_vec(), V::Str(c.into_bytes())); }
    let v = V::Object(m);
    let mut out = String::from("return ");
    profiles::lua(&v, &mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIFT: i64 = 8;
    const CTRL: i64 = 4;

    fn typed_in(text: &str, caret: usize, anchor: usize, keys: &[(i64, i64)]) -> (String, usize, usize, &'static str) {
        let mut f = Field::new(text, caret, anchor);
        let mut last = "none";
        for &(c, cap) in keys { last = key(&mut f, c, cap).0 }
        (f.string(), f.caret, f.anchor, last)
    }

    #[test]
    fn typing_replaces_what_is_selected() {
        // (a dialog opens with its value selected: typing replaces it)
        let keys: Vec<(i64, i64)> = "7/8".chars().map(|c| (c as i64, 0)).collect();
        assert_eq!(typed_in("4/4", 3, 0, &keys), ("7/8".into(), 3, 3, "edit"));
        assert_eq!(typed_in("ab", 1, 1, &[('x' as i64, 0)]), ("axb".into(), 2, 2, "edit"));
    }

    #[test]
    fn backspace_and_delete() {
        assert_eq!(typed_in("abc", 2, 2, &[(8, 0)]), ("ac".into(), 1, 1, "edit"));
        assert_eq!(typed_in("abc", 0, 0, &[(8, 0)]), ("abc".into(), 0, 0, "none"));
        assert_eq!(typed_in("abc", 1, 1, &[(KEY_DELETE, 0)]), ("ac".into(), 1, 1, "edit"));
        assert_eq!(typed_in("abc", 3, 3, &[(KEY_DELETE, 0)]), ("abc".into(), 3, 3, "none"));
        assert_eq!(typed_in("abcd", 1, 3, &[(8, 0)]), ("ad".into(), 1, 1, "edit"));
        assert_eq!(typed_in("abcd", 3, 1, &[(KEY_DELETE, 0)]), ("ad".into(), 1, 1, "edit"));
    }

    #[test]
    fn the_caret_moved_and_the_selection_made() {
        assert_eq!(typed_in("abc", 1, 1, &[(KEY_LEFT, 0)]), ("abc".into(), 0, 0, "edit"));
        assert_eq!(typed_in("abc", 0, 0, &[(KEY_LEFT, 0)]), ("abc".into(), 0, 0, "edit"));
        assert_eq!(typed_in("abc", 3, 3, &[(KEY_RIGHT, 0)]), ("abc".into(), 3, 3, "edit"));
        assert_eq!(typed_in("abc", 1, 1, &[(KEY_RIGHT, SHIFT), (KEY_RIGHT, SHIFT)]), ("abc".into(), 3, 1, "edit"));
        assert_eq!(typed_in("abc", 3, 1, &[(KEY_LEFT, 0)]), ("abc".into(), 1, 1, "edit"));    // (to the selection's start)
        assert_eq!(typed_in("abc", 1, 3, &[(KEY_RIGHT, 0)]), ("abc".into(), 3, 3, "edit"));   // (to its end)
        assert_eq!(typed_in("abc", 1, 1, &[(KEY_END, 0)]), ("abc".into(), 3, 3, "edit"));
        assert_eq!(typed_in("abc", 2, 2, &[(KEY_HOME, SHIFT)]), ("abc".into(), 0, 2, "edit"));
        assert_eq!(typed_in("abc", 1, 1, &[(1, CTRL)]), ("abc".into(), 3, 0, "edit"));
        assert_eq!(typed_in("sul tasto  now", 14, 14, &[(KEY_LEFT, CTRL), (KEY_LEFT, CTRL)]), ("sul tasto  now".into(), 4, 4, "edit"));
        assert_eq!(typed_in("sul tasto  now", 0, 0, &[(KEY_RIGHT, CTRL), (KEY_RIGHT, CTRL | SHIFT)]), ("sul tasto  now".into(), 11, 4, "edit"));
    }

    #[test]
    fn the_dialog_keys() {
        assert_eq!(typed_in("a", 1, 1, &[(13, 0)]).3, "ok");
        assert_eq!(typed_in("a", 1, 1, &[(27, 0)]).3, "cancel");
        assert_eq!(typed_in("a", 1, 1, &[(9, 0)]).3, "next");
        assert_eq!(typed_in("a", 1, 1, &[(9, SHIFT)]).3, "prev");
    }

    #[test]
    fn characters_and_not_keys() {
        // é (Latin-1, as gfx.getchar gives it), € and a CJK character ('u' << 24), AltGr's Ctrl+Alt
        assert_eq!(typed_in("", 0, 0, &[(233, 0), (0x75000000 + 0x20AC, 0), (0x75000000 + 0x4E50, 0), ('@' as i64, CTRL | 16)]),
                   ("é€乐@".into(), 4, 4, "edit"));
        // Up ('up' = 30064), F1 ('f1'), Ctrl+letters, Insert: nothing typed
        for c in [30064, 0x6631, 3, 22, 6909555, 1685026670] {
            assert_eq!(typed_in("ab", 1, 1, &[(c, 0)]), ("ab".into(), 1, 1, "none"), "{c}");
        }
    }

    #[test]
    fn the_clipboard() {
        let mut f = Field::new("sul tasto", 4, 9);
        assert_eq!(key(&mut f, 3, CTRL), ("copy", Some("tasto".into())));
        assert_eq!((f.string(), f.caret, f.anchor), ("sul tasto".into(), 4, 9));
        assert_eq!(key(&mut f, KEY_INSERT, CTRL), ("copy", Some("tasto".into())));
        assert_eq!(key(&mut f, 'c' as i64, CTRL), ("copy", Some("tasto".into())));     // (the letter, not its control)
        assert_eq!(key(&mut f, 24, CTRL), ("cut", Some("tasto".into())));
        assert_eq!((f.string(), f.caret, f.anchor), ("sul ".into(), 4, 4));
        assert_eq!(key(&mut f, 3, CTRL), ("none", None));                              // (nothing selected)
        assert_eq!(key(&mut f, 24, CTRL), ("none", None));
        assert_eq!(key(&mut f, 22, CTRL), ("paste", None));
        assert_eq!(key(&mut f, KEY_INSERT, SHIFT), ("paste", None));
        let mut g = Field::new("abc", 0, 2);
        assert_eq!(key(&mut g, KEY_DELETE, SHIFT), ("cut", Some("ab".into())));
        assert_eq!(key(&mut g, KEY_DELETE, SHIFT), ("edit", None));                    // (nothing selected: Delete)
        assert_eq!(g.string(), "");
        // pasted on one line, in place of the selection
        let mut h = Field::new("4/4", 3, 0);
        h.paste("7/8\r\nmore\tthere\u{7}");
        assert_eq!((h.string(), h.caret, h.anchor), ("7/8 more there".into(), 14, 14));
        // Ctrl with a digit or a sign types nothing; AltGr does
        assert_eq!(typed_in("", 0, 0, &[('1' as i64, CTRL), ('-' as i64, CTRL), ('{' as i64, CTRL | 16)]), ("{".into(), 1, 1, "edit"));
    }

    #[test]
    fn the_answer_as_lua() {
        let hex: String = "4/4 é".bytes().map(|b| format!("{b:02x}")).collect();
        let out = run(&serde_json::json!({ "op": "key", "text": hex, "caret": 5, "anchor": 0, "c": '7' as i64, "cap": 0 })).unwrap();
        assert_eq!(out, "return {[\"act\"]=\"edit\",[\"anchor\"]=1,[\"caret\"]=1,[\"text\"]=\"7\"}");
        let out = run(&serde_json::json!({ "op": "key", "text": hex, "caret": 9, "anchor": 9, "c": 8, "cap": 0 })).unwrap();
        assert!(out.contains("[\"caret\"]=4") && out.contains("[\"text\"]=\"4/4 \""), "{out}");
        assert!(run(&serde_json::json!({ "op": "nope" })).is_err());
        let out = run(&serde_json::json!({ "op": "key", "text": hex, "caret": 0, "anchor": 3, "c": 24, "cap": 4 })).unwrap();
        assert_eq!(out, "return {[\"act\"]=\"cut\",[\"anchor\"]=0,[\"caret\"]=0,[\"copied\"]=\"4/4\",[\"text\"]=\" \\195\\169\"}");
        let paste: String = "12".bytes().map(|b| format!("{b:02x}")).collect();
        let out = run(&serde_json::json!({ "op": "paste", "text": hex, "caret": 0, "anchor": 3, "paste": paste })).unwrap();
        assert_eq!(out, "return {[\"act\"]=\"edit\",[\"anchor\"]=2,[\"caret\"]=2,[\"text\"]=\"12 \\195\\169\"}");
    }
}
