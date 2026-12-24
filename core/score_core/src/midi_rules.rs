//! MIDI Setup's rules (score/profiles.lua's and Score Editor.lua's, docs/HOSTS.md phase 6 step
//! 21): the markings a profile has a rule for, by group, with their labels and the types each may
//! have; how a rule reads (its type, its MIDI); what a rule of a type asks for (its fields, their
//! ranges and defaults), what was typed read as a rule, else why not; the notes by name; MIDI
//! Setup's rows; and its warnings worded (a keyswitch on a note the instrument plays or in its
//! range, two markings that can't be read back apart). Rules are JSON objects as the profiles keep
//! them ({ type, note, velocity, channel, cc, value, after, ramp, program, rate, length }).

use serde_json::{json, Map, Value};

/// a rule's type and its label (P.TYPES)
pub const TYPES: [(&str, &str); 9] = [
    ("none", "None"), ("keyswitch", "Keyswitch"), ("cc", "CC"), ("program", "Program change"), ("channel", "Channel"),
    ("repeat", "Repeated notes"), ("velocity", "Velocity"), ("cc_velocity", "CC + velocity"), ("shorten", "Shorten"),
];
const TYPE_ORDER: &[&str] = &["none", "keyswitch", "cc", "program", "channel"];
const DYN_SOURCE_TYPES: &[&str] = &["none", "cc", "velocity", "cc_velocity"];
const TREMOLO_TYPES: &[&str] = &["none", "keyswitch", "cc", "repeat"];
const LENGTH_TYPES: &[&str] = &["none", "keyswitch", "cc", "program", "channel", "shorten"];

/// the rates a tremolo played as repeated notes can have (P.RATES)
pub const RATES: [(&str, &str); 4] = [("8ths", "8ths"), ("16ths", "16ths"), ("32nds", "32nds"), ("unmeasured", "32nds, 13+ a second")];

/// the markings by group (P.GROUPS): group, then (id, label, the types it may have)
type Marking = (&'static str, &'static str, &'static [&'static str]);
pub const GROUPS: [(&str, &[Marking]); 8] = [
    ("Dynamics", &[("dyn_source", "Dynamics from", DYN_SOURCE_TYPES), ("ppp", "ppp", TYPE_ORDER), ("pp", "pp", TYPE_ORDER),
                   ("p", "p", TYPE_ORDER), ("mp", "mp", TYPE_ORDER), ("mf", "mf", TYPE_ORDER), ("f", "f", TYPE_ORDER),
                   ("ff", "ff", TYPE_ORDER), ("fff", "fff", TYPE_ORDER), ("fp", "fp", TYPE_ORDER), ("sfz", "sfz", TYPE_ORDER),
                   ("hairpin", "Crescendo / diminuendo", TYPE_ORDER)]),
    ("Articulations", &[("ord", "ord. (a keyswitch's marking ends)", TYPE_ORDER), ("staccato", "Staccato", LENGTH_TYPES),
                        ("staccatissimo", "Staccatissimo", LENGTH_TYPES), ("tenuto", "Tenuto", TYPE_ORDER),
                        ("accent", "Accent", TYPE_ORDER), ("marcato", "Marcato", TYPE_ORDER)]),
    ("Techniques", &[("arco", "arco / ord.", TYPE_ORDER), ("pizzicato", "pizz.", TYPE_ORDER), ("snap_pizz", "snap pizz.", TYPE_ORDER),
                     ("col_legno", "col legno", TYPE_ORDER), ("harmonics", "harm.", TYPE_ORDER), ("flutter", "flz.", TYPE_ORDER),
                     ("sul_tasto", "sul tasto", TYPE_ORDER), ("sul_pont", "sul pont.", TYPE_ORDER)]),
    ("Mutes", &[("open", "open", TYPE_ORDER), ("straight_mute", "straight mute", TYPE_ORDER), ("cup_mute", "cup mute", TYPE_ORDER),
                ("bucket_mute", "bucket mute", TYPE_ORDER), ("harmon_mute", "harmon mute", TYPE_ORDER), ("plunger", "plunger", TYPE_ORDER),
                ("con_sord", "con sord.", TYPE_ORDER)]),
    ("Vibrato", &[("vibrato", "vib.", TYPE_ORDER), ("senza_vib", "senza vib.", TYPE_ORDER), ("molto_vib", "molto vib.", TYPE_ORDER)]),
    ("Slurs and portamento", &[("slur", "Slur", TYPE_ORDER), ("portamento", "Portamento", TYPE_ORDER)]),
    ("Tremolo", &[("tremolo_1", "1 stroke", TREMOLO_TYPES), ("tremolo_2", "2 strokes", TREMOLO_TYPES),
                  ("tremolo_3", "3 strokes", TREMOLO_TYPES), ("tremolo_unmeasured", "Unmeasured", TREMOLO_TYPES)]),
    ("Other", &[("let_ring", "Let ring", TYPE_ORDER), ("pedal", "Sustain pedal", TYPE_ORDER)]),
];

fn markings() -> impl Iterator<Item = (&'static str, &'static Marking)> {
    GROUPS.iter().flat_map(|(g, ms)| ms.iter().map(move |m| (*g, m)))
}
pub(crate) fn type_label(t: &str) -> String { TYPES.iter().find(|x| x.0 == t).map_or_else(|| t.to_owned(), |x| x.1.to_owned()) }

/// a marking's label, and the types its rule may have (none: not a marking)
pub(crate) fn label(id: &str) -> String { markings().find(|(_, m)| m.0 == id).map_or_else(|| id.to_owned(), |(_, m)| m.1.to_owned()) }
pub(crate) fn types(id: &str) -> Option<&'static [&'static str]> { markings().find(|(_, m)| m.0 == id).map(|(_, m)| m.2) }

const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// a MIDI note's name (60: C4)
pub fn note_name(n: i64) -> String { format!("{}{}", NOTE_NAMES[n.rem_euclid(12) as usize], n.div_euclid(12) - 1) }

/// Lua's %s: the characters it trims
fn trim(s: &str) -> &str { s.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')) }

/// a note typed: a MIDI number (0..127) or a name (C4 is 60; C#4, Db4; down to C-1), else none
pub fn parse_note(text: &str) -> Option<i64> {
    let t = trim(text);
    let n = if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) {
        t.parse::<i64>().ok()?
    } else {
        let mut cs = t.chars();
        let base = match cs.next()?.to_ascii_uppercase() { 'C' => 0, 'D' => 2, 'E' => 4, 'F' => 5, 'G' => 7, 'A' => 9, 'B' => 11, _ => return None };
        let rest = cs.as_str();
        let (acc, oct) = match rest.chars().next() { Some('#') => (1, &rest[1..]), Some('b') => (-1, &rest[1..]), _ => (0, rest) };
        let digits = oct.strip_prefix('-').unwrap_or(oct);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) { return None }
        (oct.parse::<i64>().ok()? + 1) * 12 + base + acc
    };
    (0..=127).contains(&n).then_some(n)
}

/// a number as the Lua's `..` writes it (11, 11.5)
fn show(v: &Value) -> String {
    match v {
        Value::Number(n) => match n.as_f64() { Some(x) if x.is_finite() && x == x.trunc() && x.abs() < 9.0e15 => format!("{}", x as i64), _ => n.to_string() }, Value::String(s) => s.clone(), Value::Bool(b) => b.to_string(), _ => "?".into() }
}
fn f(v: &Value, k: &str) -> Option<f64> { v.get(k).and_then(Value::as_f64) }

/// a rule as MIDI Setup shows it: its type's label, its MIDI
pub fn rule_text(rule: &Value) -> (String, String) {
    let t = rule.get("type").and_then(Value::as_str).unwrap_or("none");
    let field = |k: &str| rule.get(k).filter(|v| !v.is_null());
    let v = match t {
        "cc" | "cc_velocity" => {
            let mut v = format!("CC{}", field("cc").map_or("?".into(), show));
            if field("ramp").is_some_and(|r| r != &Value::Bool(false)) { v.push_str(" = ramp") }
            else if let Some(x) = field("value") {
                v.push_str(&format!(" = {}", show(x)));
                if let Some(a) = field("after") { v.push_str(&format!(", then {}", show(a))) }
            }
            v
        }
        "keyswitch" => {
            let mut v = f(rule, "note").map_or("?".into(), |n| note_name(n as i64));
            if let Some(x) = field("velocity").filter(|x| x.as_f64() != Some(100.0)) { v.push_str(&format!(", vel {}", show(x))) }
            if let Some(x) = field("channel").filter(|x| x.as_f64() != Some(1.0)) { v.push_str(&format!(", ch {}", show(x))) }
            v
        }
        "program" => format!("Program {}", field("program").map_or("?".into(), show)),
        "channel" => format!("Channel {}", field("channel").map_or("?".into(), show)),
        "repeat" => {
            let r = rule.get("rate").and_then(Value::as_str);
            RATES.iter().find(|x| Some(x.0) == r).map_or_else(|| r.unwrap_or("").to_owned(), |x| x.1.to_owned())
        }
        "shorten" => format!("{}% of written", field("length").map_or("?".into(), show)),
        _ => String::new(),
    };
    (type_label(t), v)
}

/// a field a rule asks for (P.fields): key, caption, kind ("note", "int", "choice"), min, max, default
pub(crate) struct Field { pub key: &'static str, pub caption: &'static str, pub kind: &'static str, min: i64, max: i64, pub default: Value }
fn field(key: &'static str, caption: &'static str, kind: &'static str, min: i64, max: i64, default: Value) -> Field {
    Field { key, caption, kind, min, max, default }
}

/// what a rule of type t for marking id asks for, in order (dyn_cc: the controller a new dynamics
/// rule starts with, the profile's dynamics source). None and Velocity ask for nothing.
pub(crate) fn fields(id: &str, t: &str, dyn_cc: i64) -> Vec<Field> {
    let ctl = || field("cc", "Controller", "int", 0, 127, json!(dyn_cc));
    match t {
        "keyswitch" => vec![field("note", "Note (C1 or 24)", "note", 0, 127, json!(24)), field("velocity", "Velocity", "int", 1, 127, json!(100)),
                            field("channel", "Channel", "int", 1, 16, json!(1))],
        "cc" if id == "dyn_source" || id == "hairpin" => vec![ctl()],
        "cc" if id == "fp" => vec![ctl(), field("value", "Value", "int", 0, 127, json!(96)), field("after", "Then", "int", 0, 127, json!(49))],
        "cc" => vec![ctl(), field("value", "Value", "int", 0, 127, json!(127))],
        "cc_velocity" => vec![ctl()],
        "program" => vec![field("program", "Program (1-128)", "int", 1, 128, json!(1))],
        "channel" => vec![field("channel", "Channel (1-16)", "int", 1, 16, json!(1))],
        "repeat" => vec![field("rate", "Rate", "choice", 0, 0, json!("16ths"))],
        "shorten" => vec![field("length", "Played length (% of written)", "int", 1, 100, json!(if id == "staccatissimo" { 25 } else { 50 }))],
        _ => vec![],
    }
}

/// a field's value as the dialog shows it (the rule's, else its default)
pub(crate) fn field_text(key: &str, kind: &str, default: &Value, rule: &Value) -> String {
    let v = rule.get(key).filter(|v| !v.is_null()).unwrap_or(default);
    if kind == "note" { return v.as_f64().map_or("?".into(), |n| note_name(n as i64)) }
    show(v)
}

/// the rule of type t for marking id from what was typed (one text per field, in their order), else
/// why not. A rule is only what its type asks for.
pub fn rule_from(id: &str, t: &str, texts: &[String], dyn_cc: i64) -> Result<Value, String> {
    let mut rule = Map::new();
    rule.insert("type".into(), json!(t));
    if id == "hairpin" && t == "cc" { rule.insert("ramp".into(), json!(true)); }
    for (i, fd) in fields(id, t, dyn_cc).iter().enumerate() {
        let text = trim(texts.get(i).map_or("", String::as_str));
        let name = fd.caption.find(" (").filter(|_| fd.caption.ends_with(')')).map_or(fd.caption, |k| &fd.caption[..k]);
        let v = match fd.kind {
            "note" => json!(parse_note(text).ok_or_else(|| format!("{name}: a note from C-1 to G9, or a number from 0 to 127."))?),
            "choice" => {
                if !RATES.iter().any(|r| r.0 == text) { return Err("Rate: one of 8ths, 16ths, 32nds, unmeasured.".into()) }
                json!(text)
            }
            _ => {
                let digits = text.strip_prefix('-').unwrap_or(text);
                let n = (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse::<i64>().ok()).flatten();
                match n {
                    Some(n) if n >= fd.min && n <= fd.max => json!(n),
                    _ => return Err(format!("{name}: a whole number from {} to {}.", fd.min, fd.max)),
                }
            }
        };
        rule.insert(fd.key.into(), v);
    }
    Ok(Value::Object(rule))
}

/// MIDI Setup's rows for a profile's rules: a group's title, then its markings, each with its
/// label, its rule's type and MIDI as shown
pub(crate) fn rows(rules: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let mut group = "";
    for (g, (id, label, _)) in markings() {
        if g != group { group = g; out.push(json!({ "title": g })) }
        let none = json!({ "type": "none" });
        let (tt, v) = rule_text(rules.get(*id).unwrap_or(&none));
        out.push(json!({ "id": id, "label": label, "type": tt, "value": v }));
    }
    out
}

/// MIDI Setup's warnings for a profile (rules), from what the core found on each of its instrument's
/// tracks in order (tracks: [{ played: { id: "on" / "inside" }, clashes: [[a, b, kind]] (the
/// instrument's own track's) }]): by row the first said of it, the first said, how many
pub fn warnings(rules: &Value, tracks: &[Value]) -> Value {
    let none = json!({});
    let rule = |id: &str| rules.get(id).unwrap_or(&none);
    let mut by_row = Map::new();
    let mut list: Vec<String> = Vec::new();
    for t in tracks {
        for (_, (id, _, _)) in markings() {
            let Some(at) = t.get("played").and_then(|p| p.get(*id)).and_then(Value::as_str) else { continue };
            if by_row.contains_key(*id) { continue }
            let note = f(rule(id), "note").map_or("?".into(), |n| note_name(n as i64));
            let why = if at == "on" { format!("{}: keyswitch {note} is a note this instrument plays", label(id)) }
                      else { format!("{}: keyswitch {note} is in this instrument's range", label(id)) };
            by_row.insert((*id).into(), json!(why));
            list.push(why);
        }
        for c in t.get("clashes").and_then(Value::as_array).into_iter().flatten() {
            let (a, b, kind) = (c[0].as_str().unwrap_or(""), c[1].as_str().unwrap_or(""), c[2].as_str().unwrap_or(""));
            let r = rule(a);
            let what = match kind {
                "keyswitch" => format!("a keyswitch ({})", f(r, "note").map_or("?".into(), |n| note_name(n as i64))),
                "program" => format!("program {}", r.get("program").map_or("nil".into(), show)),
                _ => format!("CC {} = {}", f(r, "cc").unwrap_or(0.0) as i64, f(r, "value").unwrap_or(127.0) as i64),
            };
            let why = format!("{} and {} share {what}: can't be read back apart", label(a), label(b));
            by_row.entry(a).or_insert_with(|| json!(why));
            by_row.entry(b).or_insert_with(|| json!(why));
            list.push(why);
        }
    }
    json!({ "rows": by_row, "first": list.first(), "n": list.len() })
}

/// one of the above by its op (`of`; ScoreCore_Dialogs' op "midi_rules"), as a Lua chunk: "markings" (each [id, label, group]), "blank" (every
/// rule None), "rows" { rules }, "rule_text" { rule } ([type, MIDI]), "note_name" { n },
/// "parse_note" { text }, "fields" { id, t, dyn_cc, rule } ({ title, fields = [{ key, caption, kind,
/// min, max, default, text }], choices }), "rule_from" { id, t, texts, dyn_cc } ({ rule } or
/// { error }), "warnings" { rules, tracks }
pub fn run_lua(v: &Value) -> Result<String, String> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
    let dyn_cc = || v.get("dyn_cc").and_then(Value::as_f64).map_or(1, |x| x as i64);
    let out = match s("of") {
        "markings" => Value::Array(markings().map(|(g, m)| json!([m.0, m.1, g])).collect()),
        "blank" => Value::Object(markings().map(|(_, m)| (m.0.to_owned(), json!({ "type": "none" }))).collect()),
        "rows" => Value::Array(rows(v.get("rules").unwrap_or(&Value::Null))),
        "rule_text" => { let (a, b) = rule_text(v.get("rule").unwrap_or(&Value::Null)); json!([a, b]) }
        "note_name" => json!(note_name(v.get("n").and_then(Value::as_f64).unwrap_or(0.0) as i64)),
        "parse_note" => json!(parse_note(s("text"))),
        "fields" => {
            let rule = v.get("rule").cloned().unwrap_or(Value::Null);
            let fs: Vec<Value> = fields(s("id"), s("t"), dyn_cc()).iter().map(|fd| json!({
                "key": fd.key, "caption": fd.caption, "kind": fd.kind, "min": fd.min, "max": fd.max, "default": fd.default,
                "text": field_text(fd.key, fd.kind, &fd.default, &rule) })).collect();
            let choices: Vec<Value> = RATES.iter().map(|r| json!([r.0, r.1])).collect();
            json!({ "title": type_label(s("t")), "fields": fs, "choices": choices })
        }
        "field_text" => {
            let fd = v.get("field").unwrap_or(&Value::Null);
            json!(field_text(fd.get("key").and_then(Value::as_str).unwrap_or(""), fd.get("kind").and_then(Value::as_str).unwrap_or(""),
                             fd.get("default").unwrap_or(&Value::Null), v.get("rule").unwrap_or(&Value::Null)))
        }
        "rule_from" => {
            let texts: Vec<String> = v.get("texts").and_then(Value::as_array).map_or(vec![], |a| a.iter().map(show).collect());
            match rule_from(s("id"), s("t"), &texts, dyn_cc()) { Ok(r) => json!({ "rule": r }), Err(e) => json!({ "error": e }) }
        }
        "warnings" => warnings(v.get("rules").unwrap_or(&Value::Null), v.get("tracks").and_then(Value::as_array).map_or(&[][..], Vec::as_slice)),
        op => return Err(format!("midi rules: no op {op:?}")),
    };
    Ok(crate::wire::lua(&out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_markings_are_the_profiles() {
        let ids: Vec<&str> = markings().map(|(_, m)| m.0).collect();
        assert_eq!(ids, crate::profiles::MARKINGS);
    }

    #[test]
    fn notes_by_name_or_number() {
        let got: Vec<Option<i64>> = ["C4", "c#4", "Db4", "C-1", "G9", "24", "G#9", "H2", "128", "", " D#1 ", "Cb-1"].iter().map(|t| parse_note(t)).collect();
        assert_eq!(got, [Some(60), Some(61), Some(61), Some(0), Some(127), Some(24), None, None, None, None, Some(27), None]);
        assert_eq!(note_name(24), "C1");
        assert_eq!(note_name(0), "C-1");
    }

    #[test]
    fn rules_shown_and_typed() {
        assert_eq!(rule_text(&json!({ "type": "keyswitch", "note": 24 })), ("Keyswitch".into(), "C1".into()));
        assert_eq!(rule_text(&json!({ "type": "keyswitch", "note": 24, "velocity": 90, "channel": 3 })).1, "C1, vel 90, ch 3");
        assert_eq!(rule_text(&json!({ "type": "cc", "cc": 11, "value": 96, "after": 49 })).1, "CC11 = 96, then 49");
        assert_eq!(rule_text(&json!({ "type": "cc", "cc": 11, "ramp": true })).1, "CC11 = ramp");
        assert_eq!(rule_text(&json!({ "type": "repeat", "rate": "unmeasured" })).1, "32nds, 13+ a second");
        assert_eq!(rule_text(&json!({ "type": "shorten", "length": 50 })).1, "50% of written");
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(rule_from("staccato", "keyswitch", &t(&[" D#1 ", "90", "3"]), 11), Ok(json!({ "type": "keyswitch", "note": 27, "velocity": 90, "channel": 3 })));
        assert_eq!(rule_from("staccato", "cc", &t(&["32", "128"]), 11), Err("Value: a whole number from 0 to 127.".into()));
        assert!(rule_from("staccato", "keyswitch", &t(&["X9", "90", "1"]), 11).unwrap_err().starts_with("Note:"));
        assert_eq!(rule_from("pizzicato", "program", &t(&["0"]), 11), Err("Program: a whole number from 1 to 128.".into()));
        assert_eq!(rule_from("hairpin", "cc", &t(&["11"]), 11), Ok(json!({ "type": "cc", "cc": 11, "ramp": true })));
        assert_eq!(rule_from("dyn_source", "velocity", &[], 11), Ok(json!({ "type": "velocity" })));
        assert_eq!(rule_from("tremolo_2", "repeat", &t(&["quick"]), 11), Err("Rate: one of 8ths, 16ths, 32nds, unmeasured.".into()));
        let texts: Vec<String> = fields("mf", "cc", 1).iter().map(|fd| field_text(fd.key, fd.kind, &fd.default, &json!({ "type": "none" }))).collect();
        assert_eq!(texts, ["1", "127"]);
    }

    #[test]
    fn warnings_worded() {
        let rules = json!({ "staccato": { "type": "keyswitch", "note": 24 }, "tenuto": { "type": "keyswitch", "note": 24 },
                            "pp": { "type": "cc", "cc": 11, "value": 30 }, "p": { "type": "cc", "cc": 11, "value": 30 } });
        let w = warnings(&rules, &[json!({ "played": { "staccato": "on" } }),
                                   json!({ "played": { "staccato": "inside", "tenuto": "inside" },
                                           "clashes": [["pp", "p", "cc"], ["staccato", "tenuto", "keyswitch"]] })]);
        assert_eq!(w["n"], 4);
        assert_eq!(w["first"], "Staccato: keyswitch C1 is a note this instrument plays");
        assert_eq!(w["rows"]["tenuto"], "Tenuto: keyswitch C1 is in this instrument's range");
        assert_eq!(w["rows"]["pp"], "pp and p share CC 11 = 30: can't be read back apart");
        assert_eq!(w["rows"]["staccato"], "Staccato: keyswitch C1 is a note this instrument plays", "the first said of it");
    }
}
