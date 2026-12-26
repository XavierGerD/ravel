//! An instrument's input as the core takes it, from the core's own reading of its track (docs/HOSTS.md,
//! phase 3; phase 7 step 3, the twenty-fourth group): the text of the reading (input.rs's: a Lua table, as
//! the tests take it) made the JSON a model::Input is read from, with the names the score gives the track
//! and its takes and the track's GUID. (That JSON is what score/wire.lua's W.input made of the same table
//! until the script no longer read the score.)

use serde_json::{Map, Number, Value};

/// a value of a Lua table constructor as the core writes them (profiles::lua, source::notes_lua,
/// input::input_lua and the readers: numbers, strings, booleans, nil, tables)
#[derive(Clone, Debug, PartialEq)]
pub enum Lv { Nil, Bool(bool), Int(i64), Float(f64), Str(Vec<u8>), Table(Vec<(Lk, Lv)>) }
/// a table's key, as Lua keeps it (a float with an integer's value: that integer)
#[derive(Clone, Debug, PartialEq)]
pub enum Lk { Int(i64), Float(f64), Str(Vec<u8>) }

impl Lv {
    pub fn get(&self, k: &str) -> Option<&Lv> {
        match self {
            Lv::Table(t) => t.iter().find(|e| e.0 == Lk::Str(k.as_bytes().to_vec())).map(|e| &e.1).filter(|v| **v != Lv::Nil),
            _ => None,
        }
    }
    fn entries(&self) -> &[(Lk, Lv)] { match self { Lv::Table(t) => t, _ => &[] } }
}

struct P<'a> { b: &'a [u8], i: usize }

impl P<'_> {
    fn err<T>(&self, what: &str) -> Result<T, String> { Err(format!("handoff: {what} at {}", self.i)) }
    fn ws(&mut self) { while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() { self.i += 1 } }
    fn peek(&mut self) -> Option<u8> { self.ws(); self.b.get(self.i).copied() }
    fn eat(&mut self, c: u8) -> bool { if self.peek() == Some(c) { self.i += 1; true } else { false } }
    fn word(&mut self) -> &[u8] {
        let s = self.i;
        while self.i < self.b.len() && (self.b[self.i].is_ascii_alphanumeric() || self.b[self.i] == b'_') { self.i += 1 }
        &self.b[s..self.i]
    }

    fn value(&mut self) -> Result<Lv, String> {
        match self.peek() {
            Some(b'{') => self.table(),
            Some(b'"') => Ok(Lv::Str(self.string()?)),
            Some(b'(') => self.paren(),
            Some(c) if c == b'-' || c == b'.' || c.is_ascii_digit() => self.number(),
            Some(_) => {
                let w = self.word().to_vec();
                match &w[..] {
                    b"nil" => Ok(Lv::Nil),
                    b"true" => Ok(Lv::Bool(true)),
                    b"false" => Ok(Lv::Bool(false)),
                    b"math" if self.eat(b'.') && self.word() == b"huge" => Ok(Lv::Float(f64::INFINITY)),
                    _ => self.err("a value"),
                }
            }
            None => self.err("the end"),
        }
    }

    /// "(0/0)", "(-1e999)", "(-9223372036854775807-1)"
    fn paren(&mut self) -> Result<Lv, String> {
        self.eat(b'(');
        let a = self.value()?;
        let v = if self.eat(b'/') {
            let b = self.value()?;
            match (num(&a), num(&b)) { (Some(x), Some(y)) => Lv::Float(x / y), _ => return self.err("a division") }
        } else if self.eat(b'-') {
            match (a, self.value()?) {
                (Lv::Int(x), Lv::Int(y)) => Lv::Int(x.wrapping_sub(y)),
                (x, y) => match (num(&x), num(&y)) { (Some(x), Some(y)) => Lv::Float(x - y), _ => return self.err("a difference") },
            }
        } else { a };
        if !self.eat(b')') { return self.err("a ')'") }
        Ok(v)
    }

    fn number(&mut self) -> Result<Lv, String> {
        self.ws();
        let s = self.i;
        if self.b.get(self.i) == Some(&b'-') {
            self.i += 1;
            if self.peek() == Some(b'(') || self.peek() == Some(b'm') {   // (-math.huge, -(...))
                return match self.value()? { Lv::Int(v) => Ok(Lv::Int(v.wrapping_neg())), v => match num(&v) { Some(f) => Ok(Lv::Float(-f)), None => self.err("a number") } };
            }
        }
        while self.i < self.b.len() && (self.b[self.i].is_ascii_alphanumeric() || matches!(self.b[self.i], b'.' | b'+' | b'-')) {
            // (a '-' only right after an exponent's 'e')
            if self.b[self.i] == b'-' || self.b[self.i] == b'+' {
                if !matches!(self.b[self.i - 1], b'e' | b'E') { break }
            }
            self.i += 1;
        }
        let t = std::str::from_utf8(&self.b[s..self.i]).map_err(|_| "handoff: a number".to_string())?;
        if !t.contains(['.', 'e', 'E', 'n', 'i']) {
            if let Ok(v) = t.parse::<i64>() { return Ok(Lv::Int(v)) }
        }
        t.parse::<f64>().map(Lv::Float).or_else(|_| self.err("a number"))
    }

    fn string(&mut self) -> Result<Vec<u8>, String> {
        self.eat(b'"');
        let mut out = Vec::new();
        loop {
            let Some(&c) = self.b.get(self.i) else { return self.err("a string's end") };
            self.i += 1;
            match c {
                b'"' => return Ok(out),
                b'\\' => {
                    let Some(&e) = self.b.get(self.i) else { return self.err("an escape") };
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'), b'r' => out.push(b'\r'), b't' => out.push(b'\t'), b'a' => out.push(7),
                        b'b' => out.push(8), b'f' => out.push(12), b'v' => out.push(11),
                        b'x' => {
                            let h = self.b.get(self.i..self.i + 2).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
                            let Some(h) = h else { return self.err("a \\x escape") };
                            out.push(h);
                            self.i += 2;
                        }
                        b'0'..=b'9' => {
                            let mut v = (e - b'0') as u32;
                            for _ in 0..2 {
                                match self.b.get(self.i) { Some(d) if d.is_ascii_digit() => { v = v * 10 + (d - b'0') as u32; self.i += 1 } _ => break }
                            }
                            if v > 255 { return self.err("a decimal escape") }
                            out.push(v as u8);
                        }
                        other => out.push(other),
                    }
                }
                _ => out.push(c),
            }
        }
    }

    fn table(&mut self) -> Result<Lv, String> {
        self.eat(b'{');
        let mut out: Vec<(Lk, Lv)> = Vec::new();
        let mut n = 0i64;
        loop {
            if self.eat(b'}') { break }
            let key = if self.peek() == Some(b'[') {
                self.i += 1;
                let k = self.value()?;
                if !self.eat(b']') || !self.eat(b'=') { return self.err("a key") }
                Some(match k {
                    Lv::Int(v) => Lk::Int(v),
                    Lv::Float(f) if f == f.trunc() && f.abs() < 9.2e18 => Lk::Int(f as i64),
                    Lv::Float(f) => Lk::Float(f),
                    Lv::Str(s) => Lk::Str(s),
                    _ => return self.err("a key's kind"),
                })
            } else {
                let save = self.i;
                self.ws();
                let w = self.word().to_vec();
                if !w.is_empty() && !w[0].is_ascii_digit() && self.eat(b'=') && w != b"true" && w != b"false" && w != b"nil" {
                    Some(Lk::Str(w))
                } else { self.i = save; None }
            };
            let v = self.value()?;
            let k = match key { Some(k) => k, None => { n += 1; Lk::Int(n) } };
            if v != Lv::Nil {
                match out.iter_mut().find(|e| e.0 == k) { Some(e) => e.1 = v, None => out.push((k, v)) }
            } else {
                out.retain(|e| e.0 != k);
            }
            if !(self.eat(b',') || self.eat(b';')) {
                if !self.eat(b'}') { return self.err("a '}'") }
                break;
            }
        }
        Ok(Lv::Table(out))
    }
}

fn num(v: &Lv) -> Option<f64> { match v { Lv::Int(i) => Some(*i as f64), Lv::Float(f) => Some(*f), _ => None } }

/// a Lua table constructor as the core writes them (one value, a "return " before it or not)
pub fn parse(text: &str) -> Result<Lv, String> {
    let t = text.trim_start();
    let t = t.strip_prefix("return ").unwrap_or(t);
    let mut p = P { b: t.as_bytes(), i: 0 };
    let v = p.value()?;
    if p.peek().is_some() { return p.err("more after the value") }
    Ok(v)
}

// ---- W.input's JSON ----

/// W.num: an integer as one, a float with an integer's value (within 2^53) as that integer,
/// another finite float as itself, the rest null
fn wnum(v: &Lv) -> Value {
    match v {
        Lv::Int(i) => Value::Number((*i).into()),
        Lv::Float(f) if !f.is_finite() => Value::Null,
        Lv::Float(f) if *f == f.floor() && *f > -(2f64.powi(53)) && *f < 2f64.powi(53) => Value::Number((f.floor() as i64).into()),
        Lv::Float(f) => Number::from_f64(*f).map(Value::Number).unwrap_or(Value::Null),
        _ => Value::Null,
    }
}
fn key_text(k: &Lk) -> String {
    match k {
        Lk::Str(s) => String::from_utf8_lossy(s).into_owned(),
        Lk::Int(i) => i.to_string(),
        Lk::Float(f) => match wnum(&Lv::Float(*f)) { Value::Number(n) => n.to_string(), _ => "null".into() },
    }
}

/// W.json's value: a table with keys 1 to n as a list (an empty one: []), else an object
pub fn wvalue(v: &Lv) -> Value {
    match v {
        Lv::Nil => Value::Null,
        Lv::Bool(b) => Value::Bool(*b),
        Lv::Int(_) | Lv::Float(_) => wnum(v),
        Lv::Str(s) => Value::String(String::from_utf8_lossy(s).into_owned()),
        Lv::Table(t) => {
            let n = t.len() as i64;
            let list = t.iter().all(|e| matches!(e.0, Lk::Int(i) if i >= 1 && i <= n));
            if list {
                let mut a = vec![Value::Null; t.len()];
                for (k, x) in t { if let Lk::Int(i) = k { a[*i as usize - 1] = wvalue(x) } }
                Value::Array(a)
            } else {
                Value::Object(t.iter().map(|(k, x)| (key_text(k), wvalue(x))).collect())
            }
        }
    }
}

/// what an input is named by: its track and its takes (by their items' places on it) in the score, the
/// track's GUID
pub struct Names { pub track: String, pub guid: Option<String>, pub takes: Vec<(i64, String)> }

/// W.input's JSON for the input a reading gave (its Lua table's text)
pub fn input_json(text: &str, names: &Names) -> Result<Value, String> {
    let inp = parse(text)?;
    let mut o = Map::new();
    o.insert("name".into(), inp.get("name").map(wvalue).unwrap_or(Value::String(String::new())));
    // (short: its abbreviation as set in Instrument setup, Input.short; dropped here before 2026-12-13)
    for k in ["short", "key", "minor", "transposition", "info"] {
        if let Some(v) = inp.get(k) { o.insert(k.into(), wvalue(v)); }
    }
    fn lanes(l: &Lv) -> Value {
        let mut m = Map::new();
        for (k, list) in l.entries() {
            if *k == Lk::Str(b"v2".to_vec()) { continue }
            let evs = list.entries().iter().map(|(_, ev)| {
                let mut e = Map::new();
                e.insert("t".into(), ev.get("t").map(wnum).unwrap_or(Value::Null));
                e.insert("v".into(), ev.get("v").map(wnum).unwrap_or(Value::Null));
                e.insert("shape".into(), ev.get("shape").map(wnum).unwrap_or(Value::Number(0.into())));
                // (a marking written again on purpose: kept, codes::Cc's repeated; dropped here before 2026-12-13)
                if ev.get("repeated").is_some_and(|r| matches!(r, Lv::Bool(true))) { e.insert("repeated".into(), Value::Bool(true)); }
                Value::Object(e)
            }).collect();
            m.insert(key_text(k), Value::Array(evs));
        }
        if let Some(v2) = l.get("v2") { m.insert("v2".into(), lanes(v2)); }
        Value::Object(m)
    }
    if let Some(cc) = inp.get("cc") { o.insert("cc".into(), lanes(cc)); }
    if let Some(v) = inp.get("dyn_cc") { o.insert("dyn_cc".into(), wvalue(v)); }
    o.insert("track".into(), Value::String(names.track.clone()));
    if let Some(g) = &names.guid { o.insert("guid".into(), Value::String(g.clone())); }
    for k in ["folder", "group", "perc_pitch", "drums", "kit", "dynamics", "hand_index"] {
        if let Some(v) = inp.get(k) { o.insert(k.into(), wvalue(v)); }
    }
    if let Some(v) = inp.get("dynamics_staff").filter(|v| !v.entries().is_empty()) { o.insert("dynamics_staff".into(), wvalue(v)); }
    for k in ["pedals", "custom_marks"] {
        if let Some(v) = inp.get(k) { o.insert(k.into(), wvalue(v)); }
    }
    if let Some(v) = inp.get("pin_text").filter(|v| !v.entries().is_empty()) {
        let mut ticks: Vec<&Lk> = v.entries().iter().map(|e| &e.0).collect();
        ticks.sort_by(|a, b| {
            let f = |k: &Lk| match k { Lk::Int(i) => *i as f64, Lk::Float(f) => *f, Lk::Str(_) => f64::NAN };
            f(a).partial_cmp(&f(b)).unwrap_or(std::cmp::Ordering::Equal)
        });
        let list = ticks.into_iter().map(|k| match k { Lk::Int(i) => wnum(&Lv::Int(*i)), Lk::Float(f) => wnum(&Lv::Float(*f)), Lk::Str(_) => Value::Null }).collect();
        o.insert("pin_text".into(), Value::Array(list));
    }
    let mut notes = Vec::new();
    for (_, n) in inp.get("notes").map(Lv::entries).unwrap_or(&[]) {
        let mut m = Map::new();
        let int = |k: &str| match n.get(k) { Some(Lv::Int(i)) => Ok(Value::Number((*i).into())), _ => Err(format!("handoff: a note's {k}")) };
        for k in ["s", "e", "p"] { m.insert(k.into(), int(k)?); }
        if n.get("sel") == Some(&Lv::Bool(true)) { m.insert("sel".into(), Value::Bool(true)); }
        for k in ["diff", "twin"] { if n.get(k) == Some(&Lv::Bool(true)) { m.insert(k.into(), Value::Bool(true)); } }
        if let (Some(Lv::Int(item)), Some(Lv::Int(index))) = (n.get("item"), n.get("index")) {
            let take = names.takes.iter().find(|e| e.0 == *item).ok_or("handoff: a note's take not named")?;
            let mut id = Map::new();
            id.insert("take".into(), Value::String(take.1.clone()));
            id.insert("index".into(), Value::Number((*index).into()));
            m.insert("id".into(), Value::Object(id));
        }
        for k in ["spell", "cross", "orn_end", "voice", "play_s", "play_e", "vel"] {
            if let Some(v) = n.get(k) { m.insert(k.into(), wnum(v)); }
        }
        for k in ["look", "orn"] {
            if let Some(v) = n.get(k) { m.insert(k.into(), wvalue(v)); }
        }
        for k in ["cuts", "grace"] {
            if let Some(v) = n.get(k) { m.insert(k.into(), wvalue(v)); }
        }
        notes.push(Value::Object(m));
    }
    o.insert("notes".into(), Value::Array(notes));
    // (its cues: their notes as they are, notation only)
    if let Some(v) = inp.get("cues").filter(|v| !v.entries().is_empty()) { o.insert("cues".into(), wvalue(v)); }
    Ok(Value::Object(o))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_core_writes() {
        let v = parse(r#"return {name="Fl\233\"",[480]=true,x={1,2.5,-3},y=(0/0),z=(-1e999),w=(-9223372036854775807-1),e=1e20,q=-0.0,[2.0]=1}"#).unwrap();
        assert_eq!(v.get("name"), Some(&Lv::Str(b"Fl\xe9\"".to_vec())));
        assert_eq!(v.get("x"), Some(&Lv::Table(vec![(Lk::Int(1), Lv::Int(1)), (Lk::Int(2), Lv::Float(2.5)), (Lk::Int(3), Lv::Int(-3))])));
        assert!(matches!(v.get("y"), Some(Lv::Float(f)) if f.is_nan()));
        assert_eq!(v.get("z"), Some(&Lv::Float(f64::NEG_INFINITY)));
        assert_eq!(v.get("w"), Some(&Lv::Int(i64::MIN)));
        assert_eq!(v.get("e"), Some(&Lv::Float(1e20)));
        assert_eq!(wvalue(v.get("x").unwrap()).to_string(), "[1,2.5,-3]");
        assert_eq!(wvalue(&Lv::Float(-0.0)).to_string(), "0");
        assert_eq!(wvalue(&Lv::Table(vec![])).to_string(), "[]");
        assert!(v.entries().iter().any(|e| e.0 == Lk::Int(2)), "a float key with an integer's value is that integer");
    }
}
