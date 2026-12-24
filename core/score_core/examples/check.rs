//! cargo run --example check < queries: the core's answers to the questions tools/check_core.py
//! asks Lua too, one JSON array a line in, one JSON value a line out.

use std::io::{BufRead, Write};

use score_core::{theory as t, util};
use serde_json::{json, Value};

fn main() {
    let stdin = std::io::stdin();
    let mut out = std::io::BufWriter::new(std::io::stdout());
    for line in stdin.lock().lines() {
        let q: Vec<Value> = serde_json::from_str(&line.unwrap()).unwrap();
        let i = |k: usize| q[k].as_i64().unwrap();
        let s = |k: usize| q[k].as_str().unwrap().to_string();
        let a = match q[0].as_str().unwrap() {
            "spell" => {
                let (st, al, oc) = t::spell(i(1), i(2), q[3].as_bool().unwrap());
                json!([st, al, oc])
            }
            "spell_as" => match t::spell_as(i(1), i(2)) {
                Some((a, o)) => json!([a, o]),
                None => Value::Null,
            },
            "key_signature" => json!(t::key_signature(i(1), &s(2)).iter().map(|(g, p)| json!([g, p])).collect::<Vec<_>>()),
            "detect_key" => {
                let notes: Vec<(i64, i64, i64)> = q[1].as_array().unwrap().iter()
                    .map(|n| (n[0].as_i64().unwrap(), n[1].as_i64().unwrap(), n[2].as_i64().unwrap())).collect();
                let (f, m) = t::detect_key(notes.into_iter());
                json!([f, m])
            }
            "instrument" => {
                let ps: Vec<i64> = q[2].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();
                let inf = t::instrument(&s(1), &ps);
                json!({ "clef": inf.clef, "shift": inf.shift, "grand": inf.grand, "octave_mark": inf.octave_mark, "perc": inf.perc })
            }
            "sort" => {
                // items [key, tag]: sorted by key, the tags' order out (ties as Lua leaves them)
                let mut v: Vec<(i64, i64)> = q[1].as_array().unwrap().iter()
                    .map(|p| (p[0].as_i64().unwrap(), p[1].as_i64().unwrap())).collect();
                util::lua_sort(&mut v, |a, b| a.0 < b.0);
                json!(v.iter().map(|p| p.1).collect::<Vec<_>>())
            }
            other => panic!("no question {other}"),
        };
        writeln!(out, "{a}").unwrap();
    }
}
