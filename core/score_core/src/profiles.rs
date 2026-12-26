//! MIDI profiles' data (MIDI_PROFILES.md), ported from score/profiles.lua (docs/HOSTS.md, phase
//! 1): a profile file read (`from_json`: P.from_json, with P.decode) and written (`to_json`:
//! P.to_json, with P.encode). The JSON is read and written as the Lua's own reader and writer do,
//! byte for byte (its errors and their places too: tests/test_profiles_core.py compares them), not
//! as serde_json would: what the editor saved before reads the same after.
//!
//! Strings are bytes, as Lua's are (a file need not be UTF-8; a `\u` escape of a lone surrogate
//! gives the 3 bytes Lua's utf8.char gives).

use std::collections::BTreeMap;
use std::fmt::Write;

pub const FORMAT: &str = "ScoreEditor MIDI profile";
pub const VERSION: i64 = 1;

/// the markings a profile has a rule for, in P.GROUPS' order
pub const MARKINGS: [&str; 44] = [
    "dyn_source", "ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "fp", "sfz", "hairpin",
    "ord", "staccato", "staccatissimo", "tenuto", "accent", "marcato",
    "arco", "pizzicato", "snap_pizz", "col_legno", "harmonics", "flutter", "sul_tasto", "sul_pont",
    "open", "straight_mute", "cup_mute", "bucket_mute", "harmon_mute", "plunger", "con_sord",
    "vibrato", "senza_vib", "molto_vib",
    "slur", "portamento",
    "tremolo_1", "tremolo_2", "tremolo_3", "tremolo_unmeasured",
    "let_ring", "pedal",
];
/// a rule's types (P.TYPES' keys)
pub const TYPES: [&str; 9] = ["none", "keyswitch", "cc", "program", "channel", "repeat", "velocity", "cc_velocity", "shorten"];

/// a value as the Lua's reader makes it: a table is an array (from `[...]`) or keyed by strings
/// (from `{...}`); a null is no value (left out of its table)
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(Vec<u8>),
    Array(Vec<Value>),
    Object(BTreeMap<Vec<u8>, Value>),
}
impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self { Value::Object(m) => m.get(key.as_bytes()), _ => None }
    }
    fn is_table(&self) -> bool { matches!(self, Value::Array(_) | Value::Object(_)) }
    pub fn str_is(&self, s: &str) -> bool { matches!(self, Value::Str(b) if b == s.as_bytes()) }
    /// a whole number (an integer, or a float without a fraction)
    pub fn int(&self) -> Option<i64> {
        match self { Value::Int(i) => Some(*i), Value::Float(f) if f.fract() == 0.0 && f.is_finite() => Some(*f as i64), _ => None }
    }
}

// ---- the reader (P.decode) ----

struct Reader<'a> { s: &'a [u8], i: usize }

impl Reader<'_> {
    /// (an error where the reader is: its place 1-based, as the Lua's i)
    fn err<T>(&self, msg: &[u8]) -> Result<T, Vec<u8>> {
        let mut m = msg.to_vec();
        m.extend_from_slice(format!(" at character {}", self.i + 1).as_bytes());
        Err(m)
    }
    fn at(&self, k: usize) -> Option<u8> { self.s.get(k).copied() }
    fn ws(&mut self) {
        self.i = (self.i..self.s.len()).find(|&k| !matches!(self.s[k], b' ' | b'\t' | b'\r' | b'\n')).unwrap_or(self.s.len());
    }
    fn starts(&self, word: &str) -> bool { self.s.get(self.i..self.i + word.len()) == Some(word.as_bytes()) }

    fn string(&mut self) -> Result<Vec<u8>, Vec<u8>> {
        let mut out = Vec::new();
        self.i += 1;
        loop {
            let Some(c) = self.at(self.i) else { return self.err(b"unfinished string") };
            match c {
                b'"' => { self.i += 1; return Ok(out) }
                b'\\' => {
                    let e = self.at(self.i + 1);
                    let mapped = match e {
                        Some(b'"') => Some(b'"'), Some(b'\\') => Some(b'\\'), Some(b'/') => Some(b'/'),
                        Some(b'b') => Some(8), Some(b'f') => Some(12), Some(b'n') => Some(b'\n'),
                        Some(b'r') => Some(b'\r'), Some(b't') => Some(b'\t'), _ => None,
                    };
                    if let Some(m) = mapped { out.push(m); self.i += 2 }
                    else if e == Some(b'u') {
                        let hex = self.s.get(self.i + 2..(self.i + 6).min(self.s.len())).unwrap_or(&[]);
                        if hex.len() != 4 || !hex.iter().all(u8::is_ascii_hexdigit) { return self.err(b"bad \\u escape") }
                        let code = u32::from_str_radix(std::str::from_utf8(hex).unwrap_or("0"), 16).unwrap_or(0);
                        utf8_char(code, &mut out);
                        self.i += 6;
                    } else { return self.err(b"bad escape") }
                }
                _ => { out.push(c); self.i += 1 }
            }
        }
    }

    /// a value; None: null
    fn value(&mut self) -> Result<Option<Value>, Vec<u8>> {
        self.ws();
        let c = self.at(self.i);
        match c {
            Some(b'{') => {
                let mut t = BTreeMap::new();
                self.i += 1;
                self.ws();
                if self.at(self.i) == Some(b'}') { self.i += 1; return Ok(Some(Value::Object(t))) }
                loop {
                    self.ws();
                    if self.at(self.i) != Some(b'"') { return self.err(b"expected a key") }
                    let k = self.string()?;
                    self.ws();
                    if self.at(self.i) != Some(b':') { return self.err(b"expected ':'") }
                    self.i += 1;
                    match self.value()? { Some(v) => { t.insert(k, v); } None => { t.remove(&k); } }
                    self.ws();
                    let d = self.at(self.i);
                    self.i += 1;
                    if d == Some(b'}') { return Ok(Some(Value::Object(t))) }
                    if d != Some(b',') { return self.err(b"expected ',' or '}'") }
                }
            }
            Some(b'[') => {
                let mut t = Vec::new();
                self.i += 1;
                self.ws();
                if self.at(self.i) == Some(b']') { self.i += 1; return Ok(Some(Value::Array(t))) }
                loop {
                    if let Some(v) = self.value()? { t.push(v) }
                    self.ws();
                    let d = self.at(self.i);
                    self.i += 1;
                    if d == Some(b']') { return Ok(Some(Value::Array(t))) }
                    if d != Some(b',') { return self.err(b"expected ',' or ']'") }
                }
            }
            Some(b'"') => Ok(Some(Value::Str(self.string()?))),
            _ if self.starts("true") => { self.i += 4; Ok(Some(Value::Bool(true))) }
            _ if self.starts("false") => { self.i += 5; Ok(Some(Value::Bool(false))) }
            _ if self.starts("null") => { self.i += 4; Ok(None) }
            _ => {
                let unexpected = |r: &Self| {
                    let mut m = b"unexpected '".to_vec();
                    m.extend(c);
                    m.push(b'\'');
                    r.err(&m)
                };
                let Some(n) = numeral(&self.s[self.i..]) else { return unexpected(self) };
                let Some(v) = lua_tonumber(&self.s[self.i..self.i + n]) else { return unexpected(self) };
                self.i += n;
                Ok(Some(v))
            }
        }
    }
}

/// the length of what `^-?%d+%.?%d*[eE]?[-+]?%d*` matches at the start of s (None: it doesn't)
fn numeral(s: &[u8]) -> Option<usize> {
    let mut k = 0;
    if s.first() == Some(&b'-') { k += 1 }
    let d0 = k;
    while s.get(k).is_some_and(u8::is_ascii_digit) { k += 1 }
    if k == d0 { return None }
    if s.get(k) == Some(&b'.') { k += 1 }
    while s.get(k).is_some_and(u8::is_ascii_digit) { k += 1 }
    if matches!(s.get(k), Some(b'e' | b'E')) { k += 1 }
    if matches!(s.get(k), Some(b'-' | b'+')) { k += 1 }
    while s.get(k).is_some_and(u8::is_ascii_digit) { k += 1 }
    Some(k)
}

/// a numeral as Lua 5.4's tonumber reads it (only what `numeral` lets through: decimal): an integer
/// when it's digits alone and fits, else a float when it's a whole C number, else None
fn lua_tonumber(s: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(s).ok()?;
    let (neg, body) = match text.strip_prefix('-') { Some(b) => (true, b), None => (false, text) };
    if body.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(i) = text.parse::<i64>() { return Some(Value::Int(i)) }
    }
    // (a C number: digits, maybe a point and digits, maybe an exponent with its digits)
    let (mant, exp) = match body.find(['e', 'E']) { Some(p) => (&body[..p], Some(&body[p + 1..])), None => (body, None) };
    if mant.contains(['-', '+']) { return None }
    if let Some(e) = exp {
        let digits = e.strip_prefix(['-', '+']).unwrap_or(e);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) { return None }
    }
    let mant = if mant.ends_with('.') { format!("{mant}0") } else { mant.to_string() };
    let full = format!("{}{}{}", if neg { "-" } else { "" }, mant, exp.map(|e| format!("e{e}")).unwrap_or_default());
    full.parse::<f64>().ok().map(Value::Float)
}

/// a code point as Lua 5.4's utf8.char writes it (surrogates too: 3 bytes)
fn utf8_char(c: u32, out: &mut Vec<u8>) {
    if c < 0x80 { out.push(c as u8) }
    else if c < 0x800 { out.extend([0xC0 | (c >> 6) as u8, 0x80 | (c & 0x3F) as u8]) }
    else { out.extend([0xE0 | (c >> 12) as u8, 0x80 | ((c >> 6) & 0x3F) as u8, 0x80 | (c & 0x3F) as u8]) }
}

/// JSON text to a value (P.decode): None for "null", else the error as the Lua words it
pub fn decode(s: &[u8]) -> Result<Option<Value>, Vec<u8>> {
    let mut r = Reader { s, i: 0 };
    let v = r.value()?;
    r.ws();
    if r.i < s.len() { return r.err(b"text after the value") }
    Ok(v)
}

// ---- the writer (P.encode) ----

fn jstr(s: &[u8], out: &mut Vec<u8>) {
    out.push(b'"');
    for &c in s {
        match c {
            b'"' => out.extend(b"\\\""), b'\\' => out.extend(b"\\\\"),
            b'\n' => out.extend(b"\\n"), b'\r' => out.extend(b"\\r"), b'\t' => out.extend(b"\\t"),
            0..=31 | 127 => out.extend(format!("\\u{:04x}", c).as_bytes()),
            _ => out.push(c),
        }
    }
    out.push(b'"');
}

/// x as C's printf("%.14g") writes it
pub fn c_g14(x: f64) -> String { c_g(x, 14) }

/// x as C's printf("%.<p>g") writes it (p 0 taken as 1, as C does)
pub fn c_g(x: f64, p: i32) -> String {
    if x.is_nan() { return if x.is_sign_negative() { "-nan".into() } else { "nan".into() } }
    if x.is_infinite() { return if x < 0.0 { "-inf".into() } else { "inf".into() } }
    let p = p.max(1);
    #[allow(non_snake_case)]
    let P: i32 = p;
    let e = format!("{:.*e}", (P - 1) as usize, x);
    let (mant, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let strip = |s: &str| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() };
    if (-4..P).contains(&exp) {
        strip(&format!("{:.*}", (P - 1 - exp) as usize, x))
    } else {
        format!("{}e{}{:02}", strip(mant), if exp < 0 { '-' } else { '+' }, exp.abs())
    }
}

fn encode_into(v: &Value, indent: usize, out: &mut Vec<u8>) {
    let (pad, inner) = ("  ".repeat(indent), "  ".repeat(indent + 1));
    match v {
        Value::Array(a) if a.is_empty() => out.extend(b"[]"),
        Value::Object(m) if m.is_empty() => out.extend(b"[]"),     // ({} as an array too)
        Value::Array(a) => {
            out.extend(b"[\n");
            for (i, x) in a.iter().enumerate() {
                out.extend(inner.as_bytes());
                encode_into(x, indent + 1, out);
                out.extend(if i + 1 < a.len() { &b",\n"[..] } else { &b"\n"[..] });
            }
            out.extend(pad.as_bytes());
            out.push(b']');
        }
        Value::Object(m) => {
            out.extend(b"{\n");
            for (i, (k, x)) in m.iter().enumerate() {                 // (keys in byte order, as the Lua sorts them)
                out.extend(inner.as_bytes());
                jstr(k, out);
                out.extend(b": ");
                encode_into(x, indent + 1, out);
                out.extend(if i + 1 < m.len() { &b",\n"[..] } else { &b"\n"[..] });
            }
            out.extend(pad.as_bytes());
            out.push(b'}');
        }
        Value::Str(s) => jstr(s, out),
        Value::Int(i) => out.extend(i.to_string().as_bytes()),
        Value::Float(f) => {
            if *f == f.floor() && f.abs() < 2f64.powi(53) { out.extend(format!("{}", *f as i64).as_bytes()) }
            else { out.extend(c_g14(*f).as_bytes()) }
        }
        Value::Bool(b) => out.extend(if *b { &b"true"[..] } else { &b"false"[..] }),
    }
}

/// a value as JSON text (P.encode): two spaces an indent, keys sorted, a newline at the end
pub fn encode(v: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    encode_into(v, 0, &mut out);
    out.push(b'\n');
    out
}

// ---- profiles ----

/// The markings of a profile that can't be read back apart (MIDI_PROFILES.md, phase 3, step 3):
/// two on one keyswitch (its note and channel), on one program, or two writing one controller's one
/// value. The
/// dynamics' own rules aside where they share by design (*Dynamics from*, a hairpin's ramp on
/// it). Each pair once, in MARKINGS' order, with what they share: "keyswitch", "program" or "cc".
pub fn clashes(p: &Profile) -> Vec<(&'static str, &'static str, &'static str)> {
    let get = |r: &Value, k: &str| r.get(k).and_then(Value::int);
    let mut seen: Vec<(&'static str, &'static str, (i64, i64))> = Vec::new();
    let mut out = Vec::new();
    for &(id, ref r) in &p.rules {
        if matches!(id, "dyn_source" | "hairpin") { continue; }
        let Some(t) = r.get("type") else { continue };
        let what = if t.str_is("keyswitch") {
            let Some(n) = get(r, "note") else { continue };
            ("keyswitch", (n, get(r, "channel").unwrap_or(1)))
        } else if t.str_is("cc") {
            let Some(cc) = get(r, "cc") else { continue };
            ("cc", (cc, get(r, "value").unwrap_or(127)))
        } else if t.str_is("program") {
            let Some(pr) = get(r, "program") else { continue };
            ("program", (pr, get(r, "channel").unwrap_or(1)))
        } else { continue };
        for &(other, kind, at) in &seen {
            if kind == what.0 && at == what.1 { out.push((other, id, kind)); }
        }
        seen.push((id, what.0, what.1));
    }
    out
}

/// a profile as read: its name, and a rule for every marking (in MARKINGS' order)
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: Vec<u8>,
    pub rules: Vec<(&'static str, Value)>,
    /// what isn't a marking's (its file's `settings`, kept as written): `note_timing` (true: slurs and let ring
    /// written in the notes' lengths), `other_values` (true: a lane's values no
    /// marking has written as they are), `late` (how late its instruments sound: late.rs), `tremolo_switch`
    /// (true: the tremolos sent as the editor's own switch, for a plugin that plays them), `dynamics_from`
    /// (the dynamics' controller chosen by a plugin's parameter) and `given_to` (the instruments it's given
    /// the first time they're seen): by_plugin.rs. All of them: profiles/SETTINGS.md
    pub settings: Option<Value>,
}
impl Profile {
    pub fn setting(&self, key: &str) -> Option<&Value> { self.settings.as_ref()?.get(key) }
    /// whether the lanes' values no marking has (drawn in the MIDI: an instrument's own techniques) are written as they are
    pub fn other_values(&self) -> bool { matches!(self.setting("other_values"), Some(Value::Bool(true))) }
    /// whether slurs and let ring are played by the notes' lengths too
    pub fn note_timing(&self) -> bool { matches!(self.setting("note_timing"), Some(Value::Bool(true))) }
    /// whether the tremolos go to the MIDI as the editor's own switch (CC102: 1 to 3 strokes, 4 to 6 a fingered
    /// one, its second chord's pitches beside it on CC104 to 109), for a plugin that plays them; the profile's
    /// tremolo rules are then not used
    pub fn tremolo_switch(&self) -> bool { matches!(self.setting("tremolo_switch"), Some(Value::Bool(true))) }
}

fn none_rule() -> Value { Value::Object(BTreeMap::from([(b"type".to_vec(), Value::Str(b"none".to_vec()))])) }

/// a profile with nothing set (every rule None): P.blank
pub fn blank(name: &[u8]) -> Profile { Profile { name: name.to_vec(), rules: MARKINGS.iter().map(|&m| (m, none_rule())).collect(), settings: None } }

/// a profile from JSON text (P.from_json), else why not. Markings it has no rule for (or no rule
/// of a known type) are None; a rule's other settings are kept as they were written.
pub fn from_json(text: &[u8]) -> Result<Profile, Vec<u8>> {
    let v = decode(text)?;
    let v = match v { Some(v) if v.is_table() => v, _ => return Err(b"not a JSON object".to_vec()) };
    if !v.get("format").is_some_and(|f| f.str_is(FORMAT)) { return Err(b"not a Score Editor MIDI profile".to_vec()) }
    let name = match v.get("name") {
        Some(Value::Str(n)) if !n.iter().all(|c| matches!(c, b' ' | 9..=13)) => n.clone(),
        _ => return Err(b"the profile has no name".to_vec()),
    };
    let mut p = blank(&name);
    if let Some(Value::Object(rules)) = v.get("rules") {
        for (id, rule) in p.rules.iter_mut() {
            if let Some(r) = rules.get(id.as_bytes()) {
                let typed = matches!(r.get("type"), Some(Value::Str(t)) if TYPES.iter().any(|k| k.as_bytes() == t.as_slice()));
                if r.is_table() && typed { *rule = r.clone() }
            }
        }
    }
    p.settings = v.get("settings").filter(|s| matches!(s, Value::Object(m) if !m.is_empty())).cloned();
    Ok(p)
}

/// a profile as written to its file (P.to_json): its name and rules as given (a JSON object read
/// the Lua's way: `profile`'s "name" and "rules"), with the format and version
pub fn to_json(profile: &Value) -> Vec<u8> {
    let mut top = BTreeMap::new();
    top.insert(b"format".to_vec(), Value::Str(FORMAT.as_bytes().to_vec()));
    top.insert(b"version".to_vec(), Value::Int(VERSION));
    if let Some(n) = profile.get("name") { top.insert(b"name".to_vec(), n.clone()); }
    if let Some(r) = profile.get("rules") { top.insert(b"rules".to_vec(), r.clone()); }
    if let Some(s) = profile.get("settings") { top.insert(b"settings".to_vec(), s.clone()); }
    encode(&Value::Object(top))
}

// ---- to Lua ----

fn lua_str(s: &[u8], out: &mut String) {
    out.push('"');
    for &c in s {
        match c {
            b'"' => out.push_str("\\\""), b'\\' => out.push_str("\\\\"),
            32..=126 => out.push(c as char),
            _ => { let _ = write!(out, "\\{c:03}"); }
        }
    }
    out.push('"');
}

/// a value as a Lua expression (an integer stays one, a float one: 5.0; strings as their bytes;
/// keys as strings, as the Lua's reader gives them)
pub fn lua(v: &Value, out: &mut String) {
    match v {
        Value::Int(i) if *i == i64::MIN => out.push_str("(-9223372036854775807-1)"),
        Value::Int(i) => { let _ = write!(out, "{i}"); }
        Value::Float(f) if f.is_infinite() => out.push_str(if *f > 0.0 { "1e999" } else { "(-1e999)" }),
        Value::Float(f) if f.is_nan() => out.push_str("(0/0)"),
        Value::Float(f) => { let _ = write!(out, "{f:?}"); }
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Str(s) => lua_str(s, out),
        Value::Array(a) => {
            out.push('{');
            for (i, x) in a.iter().enumerate() { if i > 0 { out.push(',') } lua(x, out) }
            out.push('}');
        }
        Value::Object(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 { out.push(',') }
                out.push('[');
                lua_str(k, out);
                out.push_str("]=");
                lua(x, out);
            }
            out.push('}');
        }
    }
}

/// from_json's answer as a Lua chunk: "return { name = ..., rules = { ... } }", or
/// "return { error = ... }"
pub fn from_json_lua(text: &[u8]) -> String {
    let mut out = String::from("return {");
    match from_json(text) {
        Ok(p) => {
            out.push_str("name=");
            lua_str(&p.name, &mut out);
            out.push_str(",rules={");
            for (i, (id, r)) in p.rules.iter().enumerate() {
                if i > 0 { out.push(',') }
                let _ = write!(out, "{id}=");
                lua(r, &mut out);
            }
            out.push('}');
        }
        Err(e) => { out.push_str("error="); lua_str(&e, &mut out); }
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: &str) -> Value { Value::Str(x.as_bytes().to_vec()) }

    #[test]
    fn reads_as_the_lua_does() {
        let v = decode(b"{\"a\": [1, null, 2.5, \"x\\u00e9\"], \"b\": null, \"c\": true}").unwrap().unwrap();
        let Value::Object(m) = v else { panic!() };
        assert_eq!(m.get(&b"a"[..]), Some(&Value::Array(vec![Value::Int(1), Value::Float(2.5), Value::Str("xé".as_bytes().to_vec())])));
        assert!(!m.contains_key(&b"b"[..]));                       // (null: no value)
        assert_eq!(decode(b"1."), Ok(Some(Value::Float(1.0))));
        assert_eq!(decode(b"99999999999999999999"), Ok(Some(Value::Float(1e20))));
        assert_eq!(decode(b"-0"), Ok(Some(Value::Int(0))));
        assert_eq!(decode(b"null"), Ok(None));
    }

    #[test]
    fn errors_as_the_lua_words_them() {
        assert_eq!(decode(br#"{"a": 1,}"#), Err(b"expected a key at character 9".to_vec()));
        assert_eq!(decode(b""), Err(b"unexpected '' at character 1".to_vec()));
        assert_eq!(decode(b"1e"), Err(b"unexpected '1' at character 1".to_vec()));
        assert_eq!(decode(b"[1 2]"), Err(b"expected ',' or ']' at character 5".to_vec()));
        assert_eq!(decode(br#""abc"#), Err(b"unfinished string at character 5".to_vec()));
        assert_eq!(decode(b"1 2"), Err(b"text after the value at character 3".to_vec()));
    }

    #[test]
    fn writes_as_the_lua_does() {
        let v = Value::Object(BTreeMap::from([(b"b".to_vec(), Value::Float(96.5)), (b"a".to_vec(), Value::Array(vec![Value::Int(1)])),
                                              (b"c".to_vec(), Value::Object(BTreeMap::new()))]));
        assert_eq!(String::from_utf8(encode(&v)).unwrap(), "{\n  \"a\": [\n    1\n  ],\n  \"b\": 96.5,\n  \"c\": []\n}\n");
        assert_eq!(c_g14(0.1), "0.1");
        assert_eq!(c_g14(1.0 / 3.0), "0.33333333333333");
        assert_eq!(c_g14(1e20), "1e+20");
        assert_eq!(c_g14(1.5e-7), "1.5e-07");
        assert_eq!(c_g14(123456789012345.6), "1.2345678901235e+14");
    }

    #[test]
    fn profiles() {
        let text = br#"{"format": "ScoreEditor MIDI profile", "name": "Strings", "rules": {"staccato": {"type": "keyswitch", "note": 24}, "tenuto": {"type": "teleport"}, "nonsense": {"type": "cc"}}}"#;
        let p = from_json(text).unwrap();
        assert_eq!(p.rules.len(), MARKINGS.len());
        let rule = |id: &str| p.rules.iter().find(|r| r.0 == id).map(|r| r.1.clone());
        assert_eq!(rule("staccato").and_then(|r| r.get("note").cloned()), Some(Value::Int(24)));
        assert_eq!(rule("tenuto"), Some(none_rule()));
        assert_eq!(from_json(br#"{"format": "x"}"#), Err(b"not a Score Editor MIDI profile".to_vec()));
        assert_eq!(from_json(br#"{"format": "ScoreEditor MIDI profile", "name": "  "}"#), Err(b"the profile has no name".to_vec()));
        assert_eq!(from_json(b"null"), Err(b"not a JSON object".to_vec()));
        let written = to_json(&Value::Object(BTreeMap::from([(b"name".to_vec(), s("Strings"))])));
        assert!(written.starts_with(b"{\n  \"format\": \"ScoreEditor MIDI profile\",\n  \"name\": \"Strings\",\n  \"version\": 1\n}"));
    }
    #[test]
    fn markings_that_cant_be_read_back_apart() {
        let p = from_json(br#"{"format":"ScoreEditor MIDI profile","name":"x","version":1,"rules":{
            "dyn_source":{"type":"cc","cc":1},"hairpin":{"type":"cc","cc":1},"pp":{"type":"cc","cc":1,"value":30},"p":{"type":"cc","cc":1,"value":30},
            "staccato":{"type":"keyswitch","note":24},"tenuto":{"type":"keyswitch","note":24,"channel":1},
            "accent":{"type":"keyswitch","note":24,"channel":2},
            "pizzicato":{"type":"cc","cc":40,"value":127},"col_legno":{"type":"cc","cc":40},"arco":{"type":"cc","cc":40,"value":0}}}"#).unwrap();
        assert_eq!(clashes(&p), vec![("pp", "p", "cc"), ("staccato", "tenuto", "keyswitch"), ("pizzicato", "col_legno", "cc")],
                   "the accent on another channel, arco another value, the dynamics' source and ramp apart");
    }
}
