//! cargo run --release --example golden -- <dir> [...]: the core's own dumps next to the Lua's
//! (tools/golden.py's core/golden/<name>/): from its inputs.json, rust_model.json (and, as the
//! port goes on, rust_layout.json...), for tools/golden_compare.py.

use std::path::Path;
use std::time::Instant;

use score_core::{layout, render};
use score_core::model::{self, Input, Measure, Opts};
use serde_json::Value;

fn main() {
    for dir in std::env::args().skip(1) {
        let dir = Path::new(&dir);
        let text = std::fs::read_to_string(dir.join("inputs.json")).expect("no inputs.json");
        let v: Value = serde_json::from_str(&text).unwrap();
        // a test scenario: { staves, measures, opts, layout_opts }; a project: { inputs, measures, opts }
        let list = if v.get("staves").is_some() { v["staves"].clone() } else { v["inputs"].clone() };
        let inputs: Vec<Input> = serde_json::from_value(list).expect("the inputs");
        let measures: Vec<Measure> = serde_json::from_value(v["measures"].clone()).expect("the bars");
        let opts: Opts = serde_json::from_value(v.get("opts").cloned().unwrap_or(Value::Null)).unwrap_or_default();
        let t0 = Instant::now();
        let mut staves = model::build(&inputs, &measures, &opts);
        let dt = t0.elapsed();
        let out: Vec<Value> = staves.iter().map(model::staff_value).collect();
        std::fs::write(dir.join("rust_model.json"), serde_json::to_string(&out).unwrap()).unwrap();
        // the layout: a scenario's options; a project's last pass (a page's lines), the slurs reshaped by hand
        let lopts = if let Ok(text) = std::fs::read_to_string(dir.join("layout_opts.json")) {
            let passes = layout::resolve_refs(&serde_json::from_str(&text).unwrap());
            let last = passes.as_array().unwrap().last().unwrap().clone();
            for (st, e) in staves.iter_mut().zip(last["staves"].as_array().unwrap()) {
                if let Some(m) = e["slur_shapes"].as_object() {
                    for (k, v) in m {
                        let off: Vec<f64> = v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
                        st.slur_shapes.insert(k.parse().unwrap(), off);
                    }
                }
                if let Some(m) = e["slur_flips"].as_object() {
                    for (k, v) in m { if v.as_bool() == Some(true) { st.slur_flips.insert(k.parse().unwrap(), true); } }
                }
            }
            // (a page's: its lines worked out here from the first pass's options, when there's pages_in.json)
            let first = passes.as_array().unwrap().first().unwrap();
            if dir.join("pages_in.json").exists() { layout::Opts::from_value(&first["opts"]) } else { layout::Opts::from_value(&last["opts"]) }
        } else {
            layout::Opts::from_value(v.get("layout_opts").unwrap_or(&Value::Null))
        };
        let pin: Option<score_core::pages::PageIn> = std::fs::read_to_string(dir.join("pages_in.json")).ok()
            .map(|t| serde_json::from_str(&t).expect("pages_in.json"));
        let t1 = Instant::now();
        let lay = match &pin {
            Some(pin) => {
                let (pg, lay) = score_core::pages::pages(&mut staves, &measures, &lopts, pin, None);
                std::fs::write(dir.join("rust_pages.json"), serde_json::to_string(&score_core::pages::pages_value(&pg)).unwrap()).unwrap();
                // the native view's: each page's own drawing, each line's
                let fonts = render::MockFonts;
                let t = Instant::now();
                let mut lines = String::new();
                for sy in &pg.systems {
                    lines.push_str("@line\n");
                    lines.push_str(&render::line(&lay, &pg, sy, false, &fonts));
                }
                let dr = t.elapsed();
                let decor: String = (1..=pg.count).map(|i| format!("P {i}\n{}", render::decor(&pg, i, &fonts))).collect();
                std::fs::write(dir.join("rust_lines.txt"), lines).unwrap();
                std::fs::write(dir.join("rust_decor.txt"), decor).unwrap();
                let t = Instant::now();
                let keys: Vec<u64> = pg.systems.iter().map(|sy| render::line_key(&lay, &pg, sy, false)).collect();
                let dk = t.elapsed();
                println!("{}: {} lines drawn in {:.2} ms, keyed in {:.2} ms ({} long prims, {} distinct keys)", dir.display(), pg.systems.len(),
                         dr.as_secs_f64() * 1000.0, dk.as_secs_f64() * 1000.0, lay.long.len(),
                         keys.iter().collect::<std::collections::HashSet<_>>().len());
                lay
            }
            None => layout::layout(&mut staves, &measures, &lopts, None),
        };
        let dl = t1.elapsed();
        std::fs::write(dir.join("rust_layout.json"), serde_json::to_string(&layout::layout_value(&lay, &staves)).unwrap()).unwrap();
        // (the best of a few runs: as the editor runs it, again and again, its memory warm)
        let (mut bm, mut bl) = (f64::MAX, f64::MAX);
        for _ in 0..8 {
            let t = Instant::now();
            let mut st2 = model::build(&inputs, &measures, &opts);
            bm = bm.min(t.elapsed().as_secs_f64());
            for (a, b) in st2.iter_mut().zip(&staves) { a.slur_shapes = b.slur_shapes.clone(); a.slur_flips = b.slur_flips.clone() }
            let t = Instant::now();
            match &pin {
                Some(pin) => { let _ = score_core::pages::pages(&mut st2, &measures, &lopts, pin, None); }
                None => { let _ = layout::layout(&mut st2, &measures, &lopts, None); }
            }
            bl = bl.min(t.elapsed().as_secs_f64());
        }
        println!("{}: {} staves, {} prims; first run: model {:.2} ms, layout{} {:.2} ms; warm: model {:.2} ms, layout {:.2} ms",
                 dir.display(), staves.len(), lay.prims.len(), dt.as_secs_f64() * 1000.0, if pin.is_some() { " (pages, two passes)" } else { "" },
                 dl.as_secs_f64() * 1000.0, bm * 1000.0, bl * 1000.0);
    }
}
