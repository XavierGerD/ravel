//! The score's pages exported (Score > Export, export.rs), as REAPER's dialog answers: cancelled, nothing written; the
//! title offered as the file's name, without what a name can't have; another extension typed; no file; a folder that
//! isn't there; a page or several; an 8va going on over a line said again; with the macOS extension PDF and PNG pages,
//! none made; no score; every part at once (a hidden one not, two of a name told apart, a part's own page breaks), the
//! score left as it was. (The panel, the subsets and their files: pages.rs.)
use crate::common;
use common::*;
use std::path::Path;

fn flute16() -> Project { flute(8.0, &(0..16).map(|i| n(i * Q, i * Q + Q, 60 + (i % 12) as i32)).collect::<Vec<_>>()) }
/// exported through the panel in this format, this typed in the dialog (None: cancelled): the toast, the card, the
/// file offered
fn go(s: &Session, facts: Value, typed: Option<&str>, fmt: &str) -> (Option<String>, Option<String>, Option<String>) {
    s.win(|w| { w.input = typed.map(String::from); w.last_input = None });
    call!(ScoreCore_EditorSay, json!({ "id": s.id, "op": "clear_notice" }));
    s.act("export", facts.clone());
    let mut f = facts;
    f["fmt"] = json!(fmt);
    s.act("export_go", f);
    s.win(|w| w.input = None);
    s.idle(2);
    let toast = s.st()["toasts"].as_array().and_then(|t| t.last()).and_then(Value::as_str).map(String::from);
    (toast, s.said(), s.win(|w| w.last_input.clone()).map(|a| a.defaults[0].clone()))
}
fn score(s: &Session, typed: Option<&str>, fmt: &str) -> (Option<String>, Option<String>, Option<String>) { go(s, json!({}), typed, fmt) }
fn files(dir: &Path, start: &str) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|f| f.starts_with(start)).collect();
    l.sort();
    l
}
fn session(p: Project) -> Session { let s = Session::new(p); s.idle(3); s }

#[test]
fn the_score_exported() {
    let _one = alone();
    let dir = folder("export-score");
    let d = dir.to_str().unwrap();
    let s = session(flute16());
    let (toast, said, offered) = score(&s, None, "svg");
    assert!(toast.is_none() && said.is_none() && offered.as_deref() == Some("/Score") && files(&dir, "").is_empty(), "cancelled: nothing said, nothing written: {offered:?}");
    s.act("credits", json!({ "typed": ["Trio: \"Le Lac\" / No. 2?", "", "", ""] }));
    s.idle(2);
    assert_eq!(score(&s, None, "svg").2.as_deref(), Some("/Trio Le Lac  No. 2"), "the score's title offered, without what a file's name can't have");

    let n = s.undo().len();
    assert_eq!(score(&s, Some(&format!("{d}/One.pdf")), "svg").0, Some(format!("Exported: {d}/One.svg")), "a file with another extension: One.svg written, said");
    let svg = std::fs::read_to_string(dir.join("One.svg")).unwrap();
    assert!(svg.starts_with("<svg ") && svg.contains("Le Lac"), "the page, its title");
    assert_eq!(s.undo().len(), n, "no undo step made");
    for typed in [format!("{d}/Two"), String::new()] {
        assert_eq!(score(&s, Some(&typed), if typed.is_empty() { "svg" } else { "doc" }).0.as_deref(), Some("Give a file to export to."), "a format it can't write, or no file: said ({typed:?})");
    }
    // (a toast, or a card when long: the folder's path makes it so on some machines)
    let (toast, said, _) = score(&s, Some(&format!("{d}/none/Two")), "svg");
    let told = said.or(toast).unwrap_or_default();
    assert!(told.starts_with(&format!("Export failed: {d}/none/Two.svg: ")), "a folder that isn't there: said, with the file: {told}");
    assert_eq!(files(&dir, ""), ["One.svg"]);

    let s = session(flute16().data("breaks", "0:page 1:page"));
    assert_eq!(score(&s, Some(&format!("{d}/Three")), "svg").0, Some(format!("Exported: 3 SVG files: {d}/Three-1.svg ...")), "three pages: three SVG files, said");
    assert_eq!(files(&dir, "Three"), ["Three-1.svg", "Three-2.svg", "Three-3.svg"]);
}

#[test]
fn an_8va_going_on_over_a_line() {
    let _one = alone();
    let dir = folder("export-ottava");
    let s = session(flute16().data("breaks", "0:line 1:line"));
    for (a, b, dir) in [(0, 7680, 1), (7680, 11520, -1)] {
        s.piano_roll(0, |v| for n in v.iter_mut() { n.sel = n.s >= a && n.s < b });
        s.act("ottava", json!({ "dir": dir }));
        s.idle(2);
    }
    s.piano_roll(0, |v| for n in v.iter_mut() { n.sel = false });
    score(&s, Some(dir.join("Ottava").to_str().unwrap()), "svg");
    let svg: String = files(&dir, "Ottava").iter().map(|f| std::fs::read_to_string(dir.join(f)).unwrap()).collect();
    assert_eq!(["8va", "8vb", "(8)"].map(|t| svg.matches(&format!(">{t}<")).count()), [1, 1, 1], "\"(8)\" once, at the next line's start");
}

#[test]
fn with_the_macos_extension() {
    let _one = alone();
    let dir = folder("export-mac");
    let d = dir.to_str().unwrap();
    let s = Session::with(flute16().data("breaks", "0:page 1:page"), |w, _| { w.exports = Some(vec![]); w.pages_made = Some(3) });
    s.idle(3);
    assert_eq!(go(&s, json!({ "pdf": true }), Some(&format!("{d}/Four")), "pdf").0, Some(format!("Exported: {d}/Four.pdf")), "a PDF, said");
    let e = s.win(|w| w.exports.clone().unwrap()).pop().unwrap();
    assert_eq!((e.out, e.fmt, e.dpi, e.list.matches("P 595.276 841.890\n").count()), (format!("{d}/Four.pdf"), "pdf".into(), 300.0, 3), "the pages' drawing list given to it");
    assert!(files(&dir, "").is_empty(), "...then let go");
    assert_eq!(go(&s, json!({ "pdf": true }), Some(&format!("{d}/Four")), "png").0, Some(format!("Exported: 3 PNG files: {d}/Four-1.png ...")), "PNG pages: three files, said");
    s.win(|w| w.pages_made = Some(1));
    assert_eq!(go(&s, json!({ "pdf": true }), Some(&format!("{d}/Four")), "png").0, Some(format!("Exported: {d}/Four.png")), "one page: its file");
    s.win(|w| w.pages_made = Some(0));
    assert_eq!(go(&s, json!({ "pdf": true }), Some(&format!("{d}/Four")), "pdf").0.as_deref(), Some("Export failed (could the file be written?)"), "none made: said");
    assert!(files(&dir, "").is_empty(), "...the list let go all the same");
    let n = s.win(|w| w.exports.as_ref().unwrap().len());
    assert_eq!(go(&s, json!({ "pdf": true }), Some(&format!("{d}/Five")), "svg").0, Some(format!("Exported: 3 SVG files: {d}/Five-1.svg ...")), "SVG asked for: the core's, as without it");
    assert_eq!(s.win(|w| w.exports.as_ref().unwrap().len()), n);
}

#[test]
fn no_score() {
    let _one = alone();
    let dir = folder("export-none");
    let e = session(project(vec![]));
    let (toast, said, offered) = score(&e, Some(dir.join("Six").to_str().unwrap()), "svg");
    assert!(offered.is_none() && said.is_none() && toast.is_some_and(|t| !t.starts_with("Exported")) && files(&dir, "").is_empty(), "no score shown: nothing asked, nothing written");
}

// ---- every part at once ----

fn parts() -> Project {
    let all: Vec<N> = (0..8).map(|b| n(b * 4 * Q, (b + 1) * 4 * Q, 72 + (b % 5) as i32).vel(100)).collect();
    let two: Vec<N> = [0, 7].iter().map(|&b| n(b * 4 * Q, (b + 1) * 4 * Q, 60).vel(100)).collect();
    let it = |l: &[N]| vec![item(0.0, 16.0, l)];
    project(vec![track("Violin", it(&all)), track("Piano", vec![]), track("R.H.", it(&two)).within(1), track("L.H.", it(&two)).within(1),
                 track("violin", it(&two)), track("Hidden", it(&all)).data("hidden", "1"), track("A/B", it(&all))])
        .data("breaks", "3:line").data("credit_title", "Trio").data("part_layouts", &format!("{{\"{}\":{{\"breaks\":\"1:page\"}}}}", guid(0)))
}

#[test]
fn every_part() {
    let _one = alone();
    let dir = folder("export-parts");
    let d = dir.to_str().unwrap();
    let s = session(parts());
    s.click(s.find(json!({ "staff": 1 }))[0].clone().pipe(|h| s.hit_center(&h)));
    let view = |s: &Session| (s.layout()["staves"].as_array().map_or(0, Vec::len), systems(s), s.st()["sel"].clone(), serde_json::from_str::<Value>(&s.h.state()).unwrap()["project"].to_string(), s.undo().len());
    let before = view(&s);
    let svg = go(&s, json!({ "subset": "parts" }), Some(&format!("{d}/Every")), "svg");
    let xml = go(&s, json!({ "subset": "parts" }), Some(&format!("{d}/Every")), "musicxml");
    assert_eq!(svg.2.as_deref(), Some("/Trio"), "the file's name offered without a part's");
    let names = ["AB", "Piano", "Violin", "violin 2"];
    assert_eq!(files(&dir, "").into_iter().filter(|f| f.ends_with(".musicxml")).collect::<Vec<_>>(), names.map(|n| format!("Every - {n}.musicxml")),
               "a file for each instrument shown: two of a name told apart, a hidden one not");
    assert_eq!(files(&dir, "").into_iter().filter(|f| f.ends_with(".svg")).collect::<Vec<_>>(), ["Every - AB.svg", "Every - Piano.svg", "Every - Violin-1.svg", "Every - Violin-2.svg", "Every - violin 2.svg"],
               "...the violin's two pages two");
    assert_eq!((svg.0, xml.0), (Some(format!("Exported: 4 parts: {d}/Every - Violin-1.svg ...")), Some(format!("Exported: 4 parts: {d}/Every - Violin.musicxml ..."))), "said");
    s.idle(3);
    assert_eq!(view(&s), before, "the score shown as before, nothing written in the project, no undo step");

    for (name, tracks) in [("Violin", json!([0])), ("Piano", json!([2, 3])), ("AB", json!([6]))] {
        s.act("show_part", json!({ "tracks": tracks }));
        s.idle(3);
        go(&s, json!({ "subset": "shown" }), Some(&format!("{d}/One by one")), "svg");
        go(&s, json!({ "subset": "shown" }), Some(&format!("{d}/One by one")), "musicxml");
        for f in files(&dir, "One by one") {
            let every = f.replace("One by one", &format!("Every - {name}"));
            assert!(dir.join(&every).is_file(), "{f}: the part shown alone");
            assert_eq!(std::fs::read_to_string(dir.join(&f)).unwrap(), std::fs::read_to_string(dir.join(&every)).unwrap(), "{every}: the same as that part shown and exported");
            std::fs::remove_file(dir.join(f)).unwrap();
        }
        if name == "Piano" {
            go(&s, json!({ "subset": "parts" }), Some(&format!("{d}/From piano")), "svg");
            for f in files(&dir, "Every - ").into_iter().filter(|f| f.ends_with(".svg")) {
                assert_eq!(std::fs::read_to_string(dir.join(f.replace("Every", "From piano"))).unwrap(), std::fs::read_to_string(dir.join(&f)).unwrap(), "{f}: the same from a part");
            }
        }
    }
    drop(s);

    let s = Session::with(parts(), |w, _| w.exports = Some(vec![]));
    s.idle(3);
    let got = go(&s, json!({ "subset": "parts", "pdf": true }), Some(&format!("{d}/Mac")), "pdf");
    let mut outs: Vec<String> = s.win(|w| w.exports.clone().unwrap()).into_iter().map(|e| e.out).collect();
    outs.sort();
    assert_eq!((got.0, outs), (Some(format!("Exported: 4 parts: {d}/Mac - Violin.pdf ...")), names.map(|n| format!("{d}/Mac - {n}.pdf")).to_vec()), "PDFs with the macOS extension");
    assert!(files(&dir, "Mac").is_empty(), "the lists let go");
    let (toast, said, _) = go(&s, json!({ "subset": "parts" }), Some(&format!("{d}/none/Mac")), "svg");
    let told = said.or(toast).unwrap_or_default();
    assert!(told.starts_with("Not exported: Violin, Piano, violin 2, AB ("), "a folder that isn't there: none written, said: {told}");
}

fn systems(s: &Session) -> Vec<(i64, i64)> { list(&s.pages()["systems"]).iter().map(|y| (num(&y["m1"]) as i64, num(&y["m2"]) as i64)).collect() }
trait Pipe: Sized { fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R { f(self) } }
impl<T> Pipe for T {}
