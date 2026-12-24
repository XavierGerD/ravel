//! cargo run --release --example core_check -- <golden dir>: the core as the editor keeps it
//! (score_core::core): a first rebuild (its layout and pages written as rust_core_*.json, for
//! tools/golden_compare.py against the Lua's), then a note of one instrument changed and rebuilt,
//! the same as a core built from scratch with that change; how long each took.

use std::path::Path;

use score_core::core::Core;
use score_core::layout::{self, Opts};
use score_core::model::{self, Input, Measure};
use score_core::pages::{self, PageIn};
use serde_json::Value;

fn load(dir: &Path) -> (Vec<Input>, Vec<Measure>, model::Opts, Opts, Option<PageIn>, Value) {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("inputs.json")).unwrap()).unwrap();
    let inputs: Vec<Input> = serde_json::from_value(v["inputs"].clone()).unwrap();
    let measures: Vec<Measure> = serde_json::from_value(v["measures"].clone()).unwrap();
    let mopts: model::Opts = serde_json::from_value(v["opts"].clone()).unwrap_or_default();
    let passes = layout::resolve_refs(&serde_json::from_str(&std::fs::read_to_string(dir.join("layout_opts.json")).unwrap()).unwrap());
    let pin: Option<PageIn> = std::fs::read_to_string(dir.join("pages_in.json")).ok().map(|t| serde_json::from_str(&t).unwrap());
    let first = &passes[0];
    let lopts = if pin.is_some() { Opts::from_value(&first["opts"]) } else { Opts::from_value(&passes.as_array().unwrap().last().unwrap()["opts"]) };
    let edits = passes.as_array().unwrap().last().unwrap()["staves"].clone();
    (inputs, measures, mopts, lopts, pin, edits)
}

fn core_of(inputs: &[Input], measures: &[Measure], mopts: &model::Opts, lopts: &Opts, pin: &Option<PageIn>, edits: &Value) -> Core {
    let mut c = Core::new();
    c.set_model(measures.to_vec(), mopts.clone());
    let keys: Vec<String> = (0..inputs.len()).map(|i| format!("in{i}")).collect();
    for (k, inp) in keys.iter().zip(inputs) { c.set_input(k, inp.clone()) }
    c.set_order(&keys);
    c.lopts = lopts.clone();
    c.page = pin.clone();
    c.rebuild(None);
    // the slurs reshaped by hand, by staff (known once its staves are)
    for (i, e) in edits.as_array().unwrap().iter().enumerate() {
        let mut sh = std::collections::HashMap::new();
        let mut fl = std::collections::HashMap::new();
        if let Some(m) = e["slur_shapes"].as_object() {
            for (k, v) in m { sh.insert(k.parse().unwrap(), v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()); }
        }
        if let Some(m) = e["slur_flips"].as_object() { for (k, _) in m { fl.insert(k.parse().unwrap(), true); } }
        if !sh.is_empty() || !fl.is_empty() { c.shapes.insert(c.staff_owner(i), (sh, fl)); }
    }
    c
}

fn main() {
    let dir = std::env::args().nth(1).expect("a golden dir");
    let dir = Path::new(&dir);
    let (mut inputs, measures, mopts, lopts, pin, edits) = load(dir);
    let mut c = core_of(&inputs, &measures, &mopts, &lopts, &pin, &edits);
    let r = c.rebuild(None);
    std::fs::write(dir.join("rust_core_layout.json"), serde_json::to_string(&layout::layout_value(&c.layout, &c.staves)).unwrap()).unwrap();
    if let Some(pg) = &c.pages { std::fs::write(dir.join("rust_core_pages.json"), serde_json::to_string(&pages::pages_value(pg)).unwrap()).unwrap() }
    println!("rebuilt with nothing changed: model {:.2} ms ({} kept, {} built), layout {:.2} ms", r.model_ms, r.kept, r.built, r.layout_ms);
    // one instrument's note moved a step up, as an edit does
    let k = inputs.iter().position(|i| i.notes.len() > 10).expect("an instrument with notes");
    let mid = inputs[k].notes.len() / 2;
    inputs[k].notes[mid].p += 2;
    let mut best = (f64::MAX, f64::MAX);
    for round in 0..6 {
        inputs[k].notes[mid].p += if round % 2 == 0 { 0 } else { 0 };
        c.set_input(&format!("in{k}"), inputs[k].clone());
        let r = c.rebuild(None);
        best = (best.0.min(r.model_ms), best.1.min(r.layout_ms));
        if round == 0 {
            let p = c.layout.parts.as_ref().map(|p| (p.drawn, p.kept)).unwrap_or_default();
            println!("a note of instrument {k} changed: {} built again, {} kept; parts drawn {}, taken again {}", r.built, r.kept, p.0, p.1)
        }
    }
    // nothing changed: every part taken again
    let mut best_same = (f64::MAX, 0, 0);
    for _ in 0..4 {
        let r = c.rebuild(None);
        let p = c.layout.parts.as_ref().map(|p| (p.drawn, p.kept)).unwrap_or_default();
        if r.layout_ms < best_same.0 { best_same = (r.layout_ms, p.0, p.1) }
    }
    println!("rebuilt again, nothing changed: layout {:.2} ms (parts drawn {}, taken again {})", best_same.0, best_same.1, best_same.2);
    let mut fresh = core_of(&inputs, &measures, &mopts, &lopts, &pin, &edits);
    let rf = fresh.rebuild(None);
    let a = layout::layout_value(&c.layout, &c.staves);
    let b = layout::layout_value(&fresh.layout, &fresh.staves);
    let pa = c.pages.as_ref().map(pages::pages_value);
    let pb = fresh.pages.as_ref().map(pages::pages_value);
    println!("after the change, rebuilt: model {:.2} ms, layout {:.2} ms; from scratch: model {:.2} ms, layout {:.2} ms; {}",
             best.0, best.1, rf.model_ms, rf.layout_ms,
             if a == b && pa == pb { "the same as from scratch" } else { "NOT THE SAME as from scratch" });
}
