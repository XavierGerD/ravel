//! What crosses between the editor (Lua, through the DLL's ScoreCore_* API) and the core: JSON in
//! (an instrument's input as S.collect reads it, the project's bars and options), Lua table
//! constructors out (a rebuild's timings, the staves, the pages), which
//! the Lua reads with load() at C speed.

use std::fmt::Write;

use serde_json::{json, Map, Value};

use crate::core::Core;
use crate::layout;
use crate::model::{self, Input, Measure};
use crate::pages::{self, PageIn};

fn parse(text: &str) -> Result<Value, String> { serde_json::from_str(text).map_err(|e| e.to_string()) }

/// an instrument's input
pub fn input(text: &str) -> Result<Input, String> { serde_json::from_str(text).map_err(|e| format!("input: {e}")) }

/// the project's own: { measures, opts (the model's), layout_opts (L.layout's), page (a page's
/// lines' settings, PageIn; absent or null: no pages) }; each part given is set, the others kept
pub fn set_project(core: &mut Core, text: &str) -> Result<(), String> {
    let v = layout::resolve_refs(&parse(text)?);
    if v.get("measures").is_some() || v.get("opts").is_some() {
        let measures: Vec<Measure> = match v.get("measures") {
            Some(m) => serde_json::from_value(m.clone()).map_err(|e| format!("measures: {e}"))?,
            None => core.measures.clone(),
        };
        let opts: model::Opts = match v.get("opts") {
            Some(o) if !o.is_null() => serde_json::from_value(o.clone()).map_err(|e| format!("opts: {e}"))?,
            Some(_) => model::Opts::default(),
            None => core.mopts.clone(),
        };
        core.set_model(measures, opts);
    }
    if let Some(l) = v.get("layout_opts") { core.lopts = layout::Opts::from_value(l) }
    if let Some(p) = v.get("page") {
        core.page = if p.is_null() { None } else { Some(serde_json::from_value::<PageIn>(p.clone()).map_err(|e| format!("page: {e}"))?) };
    }
    Ok(())
}

/// the pages (pages::pages_value's), or nil
pub fn pages(core: &Core) -> Value { core.pages.as_ref().map(pages::pages_value).unwrap_or(Value::Null) }

/// a value as a Lua chunk returning it ("return { ... }"); an object's keys that are integers as
/// numeric keys
pub fn lua(v: &Value) -> String {
    let mut out = String::from("return ");
    put(&mut out, v);
    out
}

fn put(out: &mut String, v: &Value) {
    match v {
        Value::Null => out.push_str("nil"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() { let _ = write!(out, "{i}"); }
            else if let Some(u) = n.as_u64() { let _ = write!(out, "{u}"); }
            else {
                // (a whole number as an integer, as the Lua's layout has its ticks: "0", not "0.0")
                let f = n.as_f64().unwrap_or(0.0);
                if f.is_finite() && f == f.trunc() && f.abs() < 9.0e15 { let _ = write!(out, "{}", f as i64); }
                else if f.is_finite() { let _ = write!(out, "{f:?}"); } else if f.is_nan() { out.push_str("(0/0)") } else if f > 0.0 { out.push_str("math.huge") } else { out.push_str("-math.huge") }
            }
        }
        Value::String(s) => quote(out, s),
        Value::Array(a) => {
            out.push('{');
            for (i, x) in a.iter().enumerate() {
                if i > 0 { out.push(',') }
                put(out, x);
            }
            out.push('}');
        }
        Value::Object(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 { out.push(',') }
                if let Ok(n) = k.parse::<i64>() { let _ = write!(out, "[{n}]="); }
                else if is_name(k) { out.push_str(k); out.push('=') }
                else { out.push('['); quote(out, k); out.push_str("]=") }
                put(out, x);
            }
            out.push('}');
        }
    }
}

fn is_name(k: &str) -> bool {
    const RESERVED: [&str; 22] = ["and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in",
                                  "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while"];
    let mut c = k.chars();
    matches!(c.next(), Some(ch) if ch == '_' || ch.is_ascii_alphabetic()) && c.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
        && !RESERVED.contains(&k)
}

/// a Lua string literal (UTF-8 past ASCII: its bytes as they are)
fn quote(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 32 || c as u32 == 127 => { let _ = write!(out, "\\{:03}", c as u32); }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// the layout's small tables, what the editor reads of a layout itself (lay.staves, a bar's place
/// and width, mticks, height...): its hits and marks only counted (asked for by index), its time
/// map kept here (ScoreCore_XAt, TickAt); a bar's slices and header, a staff's clef by bar left
/// out (the core's own: an edit's tables are sent again whole)
pub fn layout_tables(core: &Core) -> Value {
    let l = &core.layout;
    let mut staves = layout::staves_value(l);
    // (each staff's room above and below as it was spaced: the editor keeps it and gives it back to
    // every layout after, so an edit moves the notes on the staff, not the staff: keep_extents)
    for (i, s) in staves.as_array_mut().into_iter().flatten().enumerate() {
        if let Value::Object(m) = s {
            m.remove("bar_clefs");
            if let Some(e) = l.staff_extents.get(i) { m.insert("extent".into(), json!([e.0, e.1])); }
        }
    }
    let bars: Vec<Value> = l.measures.iter().map(|b| {
        let mut m = Map::new();
        for (k, v) in [("x", b.x), ("w", b.w), ("first_x", b.first_x)] { m.insert(k.into(), json!(v)); }
        m.insert("num".into(), json!(b.num));
        m.insert("den".into(), json!(b.den));
        if let Some(v) = b.multi { m.insert("multi".into(), json!(v)); }
        if b.folded { m.insert("folded".into(), json!(true)); }
        Value::Object(m)
    }).collect();
    json!({
        "height": l.height, "width": l.width, "left": l.left, "staves": staves, "measures": bars,
        "mticks": l.mticks.iter().map(|e| json!({ "start": e.0, "len": e.1 })).collect::<Vec<_>>(),
        "hits": l.hits.len(), "marks": l.marks.len(),
    })
}

/// indices from a list ("1 5 9", 1-based) to the layout's, in range
pub fn indices(text: &str, n: usize) -> Vec<usize> {
    text.split(|c: char| !c.is_ascii_digit()).filter_map(|t| t.parse::<usize>().ok()).filter(|&i| i >= 1 && i <= n).map(|i| i - 1).collect()
}
/// indices (0-based) as a Lua list (1-based)
pub fn index_list(list: &[usize]) -> Value { Value::Array(list.iter().map(|&i| json!(i + 1)).collect()) }

