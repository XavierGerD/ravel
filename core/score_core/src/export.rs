//! The score exported (Score tab > Export): the pages as printed (render::export_pages, in points)
//! written as SVG files, or as the drawing list the host makes a PDF or PNG pages of (reaper.ScoreEditor_Export:
//! macOS's both, Linux's PNG); or its notation as MusicXML, for other programs (musicxml.rs). Was score/vector.lua's V.write_svg and V.write_list. And the export's
//! acts (was Score Editor.lua's PV.export): what
//! REAPER's dialog asks, what was typed in it done, and the user told.

use std::fmt::Write;

use serde_json::{json, Value};

use crate::actions::{text, Act};
use crate::desk::Edits;
use crate::export_panel::Can;
use crate::layout::Layout;
use crate::model::Measure;
use crate::pages::{Pages, Paper};
use crate::{musicxml, parts, project, unmeasured};
use crate::project::Writes;
use crate::render::{self, Fonts};
use score_host::Host;

const PT_MM: f64 = 72.0 / 25.4;

/// a face's ascent and descent per em (CoreText's), as REAPER sizes a gfx font (its ascent plus
/// descent the size asked for) and draws a text (its cell's top at y): for a glyph written as text
/// and for SVG (vector.lua's V.METRICS); Windows's video draws the list's music text by it (score_win's video.rs)
pub fn metrics(face: &str) -> (f64, f64) {
    match face {
        "Leland" => (2.012, 2.012),
        "Leland Text" => (0.8, 0.381),
        "Edwin" => (1.116, 0.302),          // (its Windows ones, as every view takes them: score_mac.m's score_mac_cell)
        "Arial" => (0.9053, 0.2119),
        "Times New Roman" => (0.8911, 0.2163),
        _ => (0.9, 0.22),
    }
}

/// a drawing list with its glyphs ("E face em 0 0 x y hex", on their baseline) as text ("T face size
/// 0 0 x y hex", its cell's top at y), as the macOS extension's export reads it
pub fn glyphs_as_text(ops: &str) -> String {
    let mut out = String::with_capacity(ops.len());
    for line in ops.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        if f.len() == 8 && f[0] == "E" {
            if let (Ok(em), Ok(x), Ok(y)) = (f[2].parse::<f64>(), f[5].parse::<f64>(), f[6].parse::<f64>()) {
                let (a, d) = metrics(&f[1].replace('_', " "));
                let _ = writeln!(out, "T {} {:.3} 0 0 {:.3} {:.3} {}", f[1], em * (a + d) + 1e-7, x + 1e-7, y - em * a + 1e-7, f[7]);
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// the pages as the macOS extension's drawing list: each page after "P w h" (points)
pub fn list(paper: &Paper, pages: &[String]) -> String {
    let (w, h) = (paper.w * PT_MM, paper.h * PT_MM);
    let mut out = String::new();
    for ops in pages {
        let _ = writeln!(out, "P {w:.3} {h:.3}");
        out.push_str(&glyphs_as_text(ops));
    }
    out
}

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn unhex(h: &str) -> String {
    let b: Vec<u8> = (0..h.len() / 2).filter_map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).ok()).collect();
    String::from_utf8_lossy(&b).into_owned()
}
fn num(v: f64) -> String { format!("{v:.3}") }

/// the music fonts (assets/fonts), inside an SVG that uses them: it's then drawn right where they aren't installed
pub static LELAND: &[u8] = include_bytes!("../../../assets/fonts/Leland.otf");
pub static LELAND_TEXT: &[u8] = include_bytes!("../../../assets/fonts/LelandText.otf");
/// the score's text font (MuseScore's, as Leland is its music font): regular, italic, bold, bold italic
pub static EDWIN: [&[u8]; 4] = [include_bytes!("../../../assets/fonts/Edwin-Roman.otf"), include_bytes!("../../../assets/fonts/Edwin-Italic.otf"),
                                include_bytes!("../../../assets/fonts/Edwin-Bold.otf"), include_bytes!("../../../assets/fonts/Edwin-BdIta.otf")];
fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for b in data.chunks(3) {
        let n = (b[0] as u32) << 16 | (*b.get(1).unwrap_or(&0) as u32) << 8 | *b.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { out.push(if i <= b.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }) }
    }
    out
}
/// the style that brings a drawing's own fonts along, each face it uses (none used: nothing)
fn font_faces(texts: &str) -> String {
    let used = |face: &str, style: Option<(&str, &str)>| texts.lines().any(|l| {
        let f: Vec<&str> = l.strip_prefix("T ").map_or(Vec::new(), |l| l.split(' ').collect());
        f.first() == Some(&face) && style.is_none_or(|(b, i)| f.get(2) == Some(&b) && f.get(3) == Some(&i))
    });
    let mut out = String::new();
    for (face, name, data) in [("Leland", "Leland", LELAND), ("Leland_Text", "Leland Text", LELAND_TEXT)] {
        if used(face, None) { let _ = writeln!(out, "@font-face{{font-family:\"{name}\";src:url(data:font/otf;base64,{})}}", base64(data)); }
    }
    for (k, (b, i)) in [("0", "0"), ("0", "1"), ("1", "0"), ("1", "1")].into_iter().enumerate() {
        if used("Edwin", Some((b, i))) {
            let _ = writeln!(out, "@font-face{{font-family:\"Edwin\";font-weight:{};font-style:{};src:url(data:font/otf;base64,{})}}",
                             if b == "1" { "bold" } else { "normal" }, if i == "1" { "italic" } else { "normal" }, base64(EDWIN[k]));
        }
    }
    if out.is_empty() { out } else { format!("<style>\n{out}</style>\n") }
}

/// one page as an SVG document (w, h: points)
pub fn svg(paper: &Paper, ops: &str) -> String {
    let (w, h) = (paper.w * PT_MM, paper.h * PT_MM);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}mm\" height=\"{}mm\" viewBox=\"0 0 {} {}\">\n<rect width=\"{}\" height=\"{}\" fill=\"white\"/>\n",
        num(w / PT_MM), num(h / PT_MM), num(w), num(h), num(w), num(h));
    let mut c = [0.0f64, 0.0, 0.0, 1.0];
    let (mut clips, mut depth) = (0, 0);
    let rgb = |c: &[f64; 4]| format!("rgb({},{},{})", (c[0] * 255.0 + 0.5).floor() as i64, (c[1] * 255.0 + 0.5).floor() as i64, (c[2] * 255.0 + 0.5).floor() as i64);
    let texts = glyphs_as_text(ops);
    out.push_str(&font_faces(&texts));
    for line in texts.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let n = |i: usize| f.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        let fill = || format!(" fill=\"{}\"{}", rgb(&c), if c[3] < 1.0 { format!(" fill-opacity=\"{}\"", num(c[3])) } else { String::new() });
        match f[0] {
            "C" => c = [n(1), n(2), n(3), n(4)],
            "R" => { let _ = writeln!(out, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{}/>", num(n(1)), num(n(2)), num(n(3)), num(n(4)), fill()); }
            "L" => { let _ = writeln!(out, "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\"/>", num(n(1)), num(n(2)), num(n(3)), num(n(4)), rgb(&c), num(n(5))); }
            "G" => {
                let k = n(1) as usize;
                let pts: Vec<String> = (0..k).map(|i| format!("{},{}", num(n(2 + 2 * i)), num(n(3 + 2 * i)))).collect();
                let _ = writeln!(out, "<polygon points=\"{}\"{}/>", pts.join(" "), fill());
            }
            "T" if f.len() >= 8 => {
                let face = f[1].replace('_', " ");
                let (a, d) = metrics(&face);
                let size = n(2) / (a + d);
                let _ = writeln!(out, "<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\"{}{}{}>{}</text>",
                                 num(n(5)), num(n(6) + a * size), esc(&face), num(size),
                                 if f[3] == "1" { " font-weight=\"bold\"" } else { "" }, if f[4] == "1" { " font-style=\"italic\"" } else { "" },
                                 fill(), esc(&unhex(f[7])));
            }
            "K" => {
                clips += 1;
                let _ = writeln!(out, "<clipPath id=\"c{clips}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath><g clip-path=\"url(#c{clips})\">",
                                 num(n(1)), num(n(2)), num(n(3)), num(n(4)));
                depth += 1;
            }
            "U" if depth > 0 => { out.push_str("</g>\n"); depth -= 1 }
            _ => {}
        }
    }
    for _ in 0..depth { out.push_str("</g>\n") }
    out.push_str("</svg>\n");
    out
}

/// the export written: fmt "svg" (path.svg for one page, else path-1.svg, path-2.svg...), "list" (the drawing
/// list at path, for the macOS extension) or "video" (a video's drawing list at path: the pages, then each line
/// alone, as render.rs's export_lines draws it, for video.rs's Film). Answers the files written.
pub fn write(lay: &Layout, pg: &Pages, fonts: &dyn Fonts, path: &str, fmt: &str) -> Result<Vec<String>, String> {
    let pages = render::export_pages(lay, pg, fonts);
    if pages.is_empty() { return Err("no pages".into()) }
    let put = |file: &str, text: &str| std::fs::write(file, text).map_err(|e| format!("{file}: {e}"));
    match fmt {
        "svg" => {
            let base = path.strip_suffix(".svg").unwrap_or(path);
            let mut files = Vec::new();
            for (i, ops) in pages.iter().enumerate() {
                let file = if pages.len() == 1 { format!("{base}.svg") } else { format!("{base}-{}.svg", i + 1) };
                put(&file, &svg(&pg.paper, ops))?;
                files.push(file);
            }
            Ok(files)
        }
        "list" => { put(path, &list(&pg.paper, &pages))?; Ok(vec![path.to_string()]) }
        "video" => { put(path, &list(&pg.paper, &[pages, render::export_lines(lay, pg, fonts)].concat()))?; Ok(vec![path.to_string()]) }
        _ => Err(format!("no such format: {fmt}")),
    }
}

/// the formats asked for: those the host can write (macOS's PDF and PNG, Linux's PNG) and SVG and MusicXML
fn formats(can: Can) -> &'static str {
    if can.pdf { "pdf, png, svg or musicxml" } else if can.png { "png, svg or musicxml" } else { "svg or musicxml" }
}

/// the notation shown as a MusicXML file: the files written
pub fn write_musicxml(a: &Act, path: &str) -> Result<Vec<String>, String> {
    let file = format!("{path}.musicxml");
    notation(a).and_then(|x| std::fs::write(&file, x).map_err(|e| format!("{file}: {e}"))).map(|_| vec![file])
}

/// the notation shown as a MusicXML document
fn notation(a: &Act) -> Result<String, String> {
    let bars: Vec<Measure> = a.lay.mticks.iter().enumerate().map(|(i, &(start, len))| {
        let (_, _, num, den) = a.h.measure(i as i32)?;
        Some(Measure { start, len, num: num as i64, den: den as i64 })
    }).collect::<Option<_>>().ok_or("no time map")?;
    let place = a.lay.place.as_ref().ok_or("no score")?;
    let breaks = project::breaks(a.h).into_iter().map(|(m, k)| (m.f() as usize + 1, String::from_utf8_lossy(&k).into_owned())).collect();
    let free = unmeasured::among(a.h, &bars);
    Ok(musicxml::write(a.staves, &musicxml::Score {
        bars: &bars, unmeasured: &free, syms: &crate::time_symbols::among(a.h, &bars, &free), tempos: &place.tempos, repeats: &place.repeats,
        credits: &a.pages.ok_or("no pages")?.credits, breaks: &breaks,
        folder: &|g| (0..a.h.track_count()?).filter_map(|i| a.h.track_at(i)).find(|&t| a.h.track_guid(t).as_deref() == Some(g)).and_then(|t| a.h.track_name(t)),
        tempo_at: &|q| crate::edits::tempo::qpm_at(a.h, q).ok(),
        paper: a.pages.ok_or("no pages")?.paper, staff_mm: a.ed.staff_mm,
    }))
}

/// the file's name offered: the score's title, else the project's file's (its path), without what a file's
/// name can't have
pub fn name_for(title: Option<&str>, project: &str) -> String {
    let file = project.rsplit(['/', '\\']).next().unwrap_or("");
    let of_project = file.rsplit_once('.').filter(|(n, e)| !n.is_empty() && ["rpp", "mid", "midi"].iter().any(|x| e.eq_ignore_ascii_case(x))).map(|x| x.0);
    in_a_file(title.or(of_project).unwrap_or("Score"))
}
pub(crate) fn in_a_file(name: &str) -> String { name.chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).collect() }

/// what was typed ("file|format"): the file without its extension, the format (None: neither is one, or the host
/// can't write that format)
fn asked(typed: &str, can: Can) -> Option<(&str, String)> {
    let (path, fmt) = typed.rsplit_once('|')?;
    let fmt = fmt.trim_matches(|c| matches!(c, ' ' | '\t'..='\r')).to_ascii_lowercase();
    let fmt = if fmt == "xml" { "musicxml".into() } else { fmt };
    let known = matches!(fmt.as_str(), "svg" | "musicxml") || can.pdf && fmt == "pdf" || can.png && fmt == "png" || can.video && fmt == "video";
    if path.is_empty() || !known { return None }
    let bare = path.rsplit_once('.').filter(|(n, e)| !n.is_empty() && ["pdf", "png", "svg", "musicxml", "xml", "mp4"].iter().any(|x| e.eq_ignore_ascii_case(x))).map_or(path, |p| p.0);
    Some((bare, fmt))
}

/// the file an export would write over: one of these (each without its extension), or the first page of
/// several
fn there(paths: impl Iterator<Item = String>, fmt: &str) -> Option<String> {
    let (pages, ext) = (matches!(fmt, "svg" | "png"), ext(fmt));
    paths.flat_map(|p| [Some(format!("{p}.{ext}")), pages.then(|| format!("{p}-1.{ext}"))]).flatten().find(|f| std::path::Path::new(f).exists())
}
/// a format's files' extension (a video's: .mp4)
pub fn ext(fmt: &str) -> &str { if fmt == "video" { "mp4" } else { fmt } }

/// the files written, as the notice names them
fn told(n: usize, path: &str, fmt: &str) -> String {
    if n == 1 || fmt == "pdf" { format!("Exported: {path}.{fmt}") }
    else { format!("Exported: {n} {} files: {path}-1.{fmt} ...", fmt.to_uppercase()) }
}

/// where a format's pages are written first: its own file, or the drawing list
/// a video's timeline, beside its drawing list (video.rs's Timeline as JSON)
pub fn timeline_file(list: &str) -> String { format!("{list}.timeline.json") }
fn first_file(path: &str, fmt: &str) -> String { if fmt == "svg" { format!("{path}.svg") } else if fmt == "musicxml" { path.into() } else { format!("{path}.scorelist.txt") } }

/// What an export writes: the view shown (the score, or the part shown: Export...), the full score whatever is
/// shown, every instrument's part (Export every part...), the parts chosen (their names, as parts::all gives
/// them), or the full score and every part
#[derive(Clone, Debug, PartialEq)]
pub enum Subset { Shown, Score, Parts, Chosen(Vec<String>), All }

impl Subset {
    /// an act's: its "subset" ("shown", "score", "parts", "chosen" with "only", the parts' names, or "all"), else
    /// "parts": true (every part), else the view shown
    pub fn of(op: &Value) -> Subset {
        match text(op, "subset") {
            Some("score") => Subset::Score,
            Some("parts") => Subset::Parts,
            Some("chosen") => Subset::Chosen(op.get("only").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()),
            Some("all") => Subset::All,
            Some(_) => Subset::Shown,
            None if op.get("parts").is_some_and(|v| v == true) => Subset::Parts,
            None => Subset::Shown,
        }
    }
    /// ...as an act's facts say it
    pub fn facts(&self) -> Value {
        match self {
            Subset::Shown => json!({ "subset": "shown" }),
            Subset::Score => json!({ "subset": "score" }),
            Subset::Parts => json!({ "subset": "parts" }),
            Subset::Chosen(names) => json!({ "subset": "chosen", "only": names }),
            Subset::All => json!({ "subset": "all" }),
        }
    }
    /// whether each part's files have its name added to the file's, and what was written is told part by part
    pub fn per_part(&self) -> bool { matches!(self, Subset::Parts | Subset::Chosen(_) | Subset::All) }
    /// the dialog's title
    fn title(&self) -> &'static str {
        match self {
            Subset::Shown => "Export the score",
            Subset::Score => "Export the full score",
            Subset::Parts => "Export every part",
            Subset::Chosen(_) => "Export the parts chosen",
            Subset::All => "Export the score and every part",
        }
    }
}

/// One set of files an export writes: whose (a part's name; none: the score, or the view shown), the project's
/// settings that show it (none: as it's shown now), its files' path without their extension
#[derive(Clone, Debug, PartialEq)]
/// what a job writes: whose files (none: the score), the settings that show them (none: as shown), their path; for a
/// video, the tracks (by place) whose sound it has alone (none: the whole mix)
pub struct Job { pub name: Option<String>, pub view: Option<Writes>, pub path: String, pub solo: Option<Vec<i64>> }

/// what a subset writes from `path` (without its extension): the score's files there, each part's at "path - Flute"
pub fn jobs(h: &dyn Host, subset: &Subset, path: &str) -> Result<Vec<Job>, String> {
    // (the full score: as it's shown, unless a part is)
    let score = || Job { name: None, view: (!parts::shown(h).is_empty()).then(|| parts::show(h, "")), path: path.to_string(), solo: None };
    // (each part's tracks: parts::all's, in the same order)
    let parts = |only: Option<&[String]>| -> Result<Vec<Job>, String> {
        let places = parts::instruments(h)?.into_iter().map(|e| e.1);
        Ok(parts::all(h, &in_a_file)?.into_iter().zip(places).filter(|((name, _), _)| only.is_none_or(|o| o.contains(name)))
            .map(|((name, view), places)| Job { path: format!("{path} - {name}"), name: Some(name), view: Some(view), solo: Some(places) }).collect())
    };
    // (the view shown: a part's, that part's sound)
    let shown = || parts::name(h).and_then(|_| parts::instruments(h).ok()?.into_iter().find(|(_, l)| parts::is(h, l))).map(|e| e.1);
    Ok(match subset {
        Subset::Shown => vec![Job { name: None, view: None, path: path.to_string(), solo: shown() }],
        Subset::Score => vec![score()],
        Subset::Parts => parts(None)?,
        Subset::Chosen(only) => Some(parts(Some(only))?).filter(|l| !l.is_empty()).ok_or("None of the parts chosen is in the score.")?,
        Subset::All => std::iter::once(score()).chain(parts(None)?).collect(),
    })
}

/// every part written (each one's name, none for the score; its first file or why not), as the notice says it
fn told_parts(list: &[(Option<String>, Result<String, String>)]) -> String {
    let done: Vec<(&Option<String>, &String)> = list.iter().filter_map(|e| Some((&e.0, e.1.as_ref().ok()?))).collect();
    let n = done.iter().filter(|d| d.0.is_some()).count();
    let parts = format!("{n} part{}", if n == 1 { "" } else { "s" });
    let what = if done.iter().any(|d| d.0.is_none()) { format!("the score and {parts}") } else { parts };
    let mut out = match done[..] { [] => String::new(), [(_, one)] => format!("Exported: {one}"), [(_, first), ..] => format!("Exported: {what}: {first} ...") };
    let failed: Vec<&str> = list.iter().filter(|e| e.1.is_err()).map(|e| e.0.as_deref().unwrap_or("the score")).collect();
    if let Some(Err(why)) = list.iter().map(|e| &e.1).find(|r| r.is_err()) {
        if !out.is_empty() { out += "\n" }
        out += &format!("Not exported: {} ({why})", failed.join(", "));
    }
    out
}

/// b's keys put into a (both objects)
fn merge(a: &mut Value, b: Value) {
    if let (Some(a), Value::Object(b)) = (a.as_object_mut(), b) { a.extend(b) }
}

impl Edits<'_> {
    /// these acts by their names (None: another's). The subset each is for: Subset::of its facts (the view shown
    /// unless they say otherwise; "parts": true, every part).
    /// - export (dir: where the project's files are, project: its file, pdf: the host can write PDF and PNG, as
    ///   macOS's does, png: PNG alone, as Linux's; held: the press on its item): the Export panel opened
    ///   (export_panel.rs, its acts there), for the subset if they say one. Its Export... asks for the file (export_ask).
    /// - export_to (typed: what it answered, "file|format", pdf, png; sure: over files there, else asked first): the
    ///   subset's jobs written. SVG and MusicXML here; for PDF or PNG pages their drawing lists, and the answer's run is
    ///   export_pages, on what the host makes them of: { list, out, fmt, path } for one file set, { parts,
    ///   files: [{ name, list, out, fmt }, those that failed already with why] } for one a part.
    /// - exported (as export_pages had it, each with n: the pages written): the lists let go, the user told.
    pub(crate) fn export_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        let can = Can::of(op);
        let word = |k: &str| text(op, k).unwrap_or("");
        let subset = Subset::of(op);
        match act {
            "export" => {
                let a = self.desk.act();
                if !a.shown || a.pages.is_none() { self.tell("There is no score to export."); return Some(Ok(false)) }
                // (the panel: export_panel.rs. For a subset if the item says, else as it was last)
                let what = (op.get("subset").is_some() || op.get("parts").is_some_and(|v| v == true)).then(|| subset.facts()["subset"].as_str().unwrap_or("").to_string());
                a.ed.open_export(op.get("held").is_some_and(|v| v == true), what.as_deref(), word("dir"), word("project"), can);
                a.ed.begin_press(None);                      // (the toolbar press that opened it is over)
            }
            "export_to" => {
                let Some((path, fmt)) = asked(word("typed"), can) else {
                    // (the format chosen in the Export panel: only the file can be missing)
                    let what = if op.get("fmt").is_some() { "Give a file to export to.".to_string() } else { format!("Give a file and one of the formats ({}).", formats(can)) };
                    self.desk.act().ed.say(&what);
                    return Some(Ok(false))
                };
                let a = self.desk.act();
                if subset.per_part() && (!a.shown || a.pages.is_none()) { self.tell("There is no score to export."); return Some(Ok(false)) }
                let jobs = match jobs(a.h, &subset, path) { Ok(j) => j, Err(e) => { a.ed.say(&format!("Export failed: {e}")); return Some(Ok(false)) } };
                if op.get("sure").is_none_or(|v| v != true) {
                    if let Some(file) = there(jobs.iter().map(|j| j.path.clone()), &fmt) {
                        let mut facts = json!({ "typed": word("typed"), "pdf": can.pdf, "png": can.png, "video": can.video, "parts": subset.per_part(), "sure": true });
                        merge(&mut facts, subset.facts());
                        self.answer.insert("confirm".into(), json!({ "act": "export_to", "facts": facts, "yes": "Replace", "text": format!("{file} is there already. Replace it?") }));
                        return Some(Ok(false))
                    }
                }
                // (a video: the banner shown first, then its pages laid out, a few frames later: laying out every part
                // takes a while, and nothing would show meanwhile)
                if fmt == "video" && op.get("now").is_none_or(|v| v != true) {
                    let ed = &mut self.desk.act().ed;
                    if ed.video.is_some() { ed.say("A video is being exported: wait for it, or cancel it."); return Some(Ok(false)) }
                    let title = if jobs.len() == 1 { "Exporting the video".to_string() } else { format!("Exporting {} videos", jobs.len()) };
                    ed.video_progress(Some(crate::export_panel::Progress { title, text: "Getting the pages ready...".into(), ..Default::default() }));
                    let mut facts = op.clone();
                    facts["now"] = json!(true);
                    facts["sure"] = json!(true);
                    self.script("export_video_soon", json!({ "facts": facts }));
                    return Some(Ok(false))
                }
                self.export_jobs(&subset, &jobs, path, &fmt);
            }
            "exported" if op.get("files").is_some_and(Value::is_array) => {
                let list: Vec<(Option<String>, Result<String, String>)> = op.get("files").and_then(Value::as_array).into_iter().flatten().map(|f| {
                    let word = |k: &str| text(f, k).unwrap_or("").to_string();
                    let name = text(f, "name").map(String::from);
                    for k in ["list", "film"] { if let Some(file) = text(f, k) { let _ = std::fs::remove_file(file); } }
                    if let Some(why) = text(f, "why") { return (name, Err(why.into())) }
                    let n = f.get("n").and_then(Value::as_u64).unwrap_or(0);
                    let out = word("out");
                    (name, match n {
                        0 => Err("could the file be written?".into()),
                        n if n > 1 && word("fmt") == "png" => Ok(format!("{}-1.png", out.strip_suffix(".png").unwrap_or(&out))),
                        _ => Ok(out),
                    })
                }).collect();
                let told = told_parts(&list);
                // (a video stopped: what was written before)
                let told = if op.get("cancelled").is_some_and(|v| v == true) {
                    let done = list.iter().filter(|e| e.1.is_ok()).cloned().collect::<Vec<_>>();
                    if done.is_empty() { "Video export cancelled.".into() } else { format!("Video export cancelled.\n{}", told_parts(&done)) }
                } else { told };
                self.tell(&told);
            }
            // (a video's export stopped by its banner's Cancel: the app's to do, export_video's)
            "video_cancel" => self.script("video_cancel", json!({})),
            "exported" => {
                let _ = std::fs::remove_file(word("list"));
                match op.get("n").and_then(Value::as_u64).unwrap_or(0) {
                    0 => self.tell("Export failed (could the file be written?)"),
                    n => self.tell(&told(n as usize, word("path"), word("fmt"))),
                }
            }
            _ => return self.panel_act(act, op),
        }
        Some(Ok(false))
    }
    /// REAPER's dialog asks for the file to write a subset to, in a format (the answer's run: export_ask, on { title,
    /// captions, defaults, fields: 1, fmt, pdf, parts, subset, only }; its answer is export_to's, the format after
    /// the file); the file offered: in the project's folder (dir), named for the title or the project's file, and
    /// for a part shown alone, the part
    pub(crate) fn export_ask(&mut self, subset: &Subset, fmt: &str, can: Can, dir: &str, project: &str) {
        let a = self.desk.act();
        let title = project::credits(a.h).into_iter().find(|c| c.0 == "title").and_then(|c| c.1).map(|t| String::from_utf8_lossy(&t).into_owned());
        let name = name_for(title.as_deref(), project);
        let name = match parts::name(a.h).filter(|_| *subset == Subset::Shown) { Some(p) => format!("{name} - {}", name_for(Some(&p), "")), None => name };
        let each = subset.per_part();
        let shown = match fmt { "musicxml" => "MusicXML".to_string(), "video" => "a video".into(), _ => fmt.to_uppercase() };
        // (separator=|: a folder's name may have a comma)
        let mut on = json!({ "title": format!("{} as {shown}", subset.title()), "pdf": can.pdf, "png": can.png, "video": can.video, "parts": each, "fmt": fmt, "fields": 1,
            "captions": format!("File ({}),separator=|,extrawidth=320", if each { "each part's name is added" } else { "without its extension" }),
            "defaults": format!("{dir}/{name}") });
        merge(&mut on, subset.facts());
        self.script("export_ask", on);
    }
    /// each job's files written (fmt: write's, or "musicxml"), or why not: the view shown as it is, the others each
    /// laid out for itself, in turn (the score shown after as before)
    fn write_jobs(&mut self, jobs: &[Job], fmt: &str) -> Vec<Result<Vec<String>, String>> {
        let how = match fmt { "svg" | "musicxml" | "video" => fmt, _ => "list" };
        let views: Vec<(Writes, String)> = jobs.iter().filter_map(|j| Some((j.view.clone()?, first_file(&j.path, fmt)))).collect();
        let mut laid = if views.is_empty() { Vec::new() } else { self.desk.export_views(&views, how) }.into_iter();
        jobs.iter().map(|j| match j.view {
            Some(_) => laid.next().unwrap_or_else(|| Err("not laid out".into())),
            None if fmt == "musicxml" => write_musicxml(&self.desk.act(), &j.path),
            None => self.desk.export(&first_file(&j.path, fmt), how),
        }).collect()
    }
    /// the jobs written, and the user told; or for PDF or PNG pages, their drawing lists given to the extension
    fn export_jobs(&mut self, subset: &Subset, jobs: &[Job], path: &str, fmt: &str) {
        let done = self.write_jobs(jobs, fmt);
        if fmt == "video" { return self.video_jobs(jobs, done) }
        let own = matches!(fmt, "svg" | "musicxml");
        if !subset.per_part() {
            match done.into_iter().next().unwrap_or_else(|| Err("nothing to export".into())) {
                Err(e) => self.desk.act().ed.say(&format!("Export failed: {e}")),
                Ok(files) if own => self.tell(&told(files.len(), path, fmt)),
                Ok(_) => self.script("export_pages", json!({ "list": first_file(path, fmt), "out": format!("{path}.{fmt}"), "fmt": fmt, "path": path })),
            }
            return
        }
        if own {
            let list: Vec<_> = jobs.iter().zip(done).map(|(j, r)| (j.name.clone(), r.map(|f| f.into_iter().next().unwrap_or_default()))).collect();
            self.tell(&told_parts(&list));
            return
        }
        let files: Vec<Value> = jobs.iter().zip(done).map(|(j, r)| match r {
            Ok(_) => json!({ "name": j.name, "list": first_file(&j.path, fmt), "out": format!("{}.{fmt}", j.path), "fmt": fmt }),
            Err(why) => json!({ "name": j.name, "why": why }),
        }).collect();
        self.script("export_pages", json!({ "parts": true, "files": files }));
    }
    /// each video's film made from its timeline (desk's "video" export: its pages' drawing list, its timeline beside
    /// it), as the Export panel said; the videos given to the app to make one after another (export_video: each one's
    /// name, list, film, out, start, end and solo, or why not), each its sound rendered then its frames encoded
    fn video_jobs(&mut self, jobs: &[Job], done: Vec<Result<Vec<String>, String>>) {
        let c = self.desk.act().ed.export_choice.clone();
        let files: Vec<Value> = jobs.iter().zip(done).enumerate().map(|(k, (j, r))| {
            let list = first_file(&j.path, "video");
            let film = || -> Result<Value, String> {
                r?;
                let tl = std::fs::read_to_string(timeline_file(&list)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
                let _ = std::fs::remove_file(timeline_file(&list));
                let tl = tl.as_ref().and_then(crate::video::Timeline::of_value).ok_or("no bars to play")?;
                let film = std::env::temp_dir().join(format!("ravel-video-{}-{k}.film", std::process::id()));
                std::fs::write(&film, tl.film(c.follow(), c.cursor, crate::video::SIZE, crate::video::FPS).text()).map_err(|e| e.to_string())?;
                Ok(json!({ "name": j.name, "list": list, "film": film.to_string_lossy(), "out": format!("{}.mp4", j.path),
                           "start": tl.start, "end": tl.end, "solo": j.solo }))
            };
            film().unwrap_or_else(|why| json!({ "name": j.name, "list": list, "why": why }))
        }).collect();
        self.script("export_video", json!({ "files": files }));
    }
    pub(crate) fn script(&mut self, run: &str, on: Value) {
        self.answer.insert("run".into(), json!(run));
        self.answer.insert("on".into(), on);
    }
    pub(crate) fn tell(&mut self, what: &str) { let a = self.desk.act(); a.ed.toast(what) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_offered() {
        assert_eq!(name_for(Some("Symphony: \"No. 1\" / 2"), "C:\\a\\Song.rpp"), "Symphony No. 1  2");
        assert_eq!([name_for(None, "C:\\a.b\\Été.RPP"), name_for(None, "/x/My.Song.rpp")], ["Été", "My.Song"]);
        assert_eq!([name_for(None, "/x/Op. 1.mid"), name_for(None, "/x/a.MIDI")], ["Op. 1", "a"]);
        assert_eq!([name_for(None, ""), name_for(None, "/x/.rpp"), name_for(None, "/x/été")], ["Score"; 3]);
    }

    #[test]
    fn the_parts_written_as_said() {
        let ok = |n: &str| (Some(n.to_string()), Ok(format!("/x/S - {n}.pdf")));
        let no = |n: &str| (Some(n.to_string()), Err("no room".to_string()));
        let score = |r: Result<String, String>| (None, r);
        assert_eq!(told_parts(&[ok("Flute"), ok("Oboe")]), "Exported: 2 parts: /x/S - Flute.pdf ...");
        assert_eq!(told_parts(&[ok("Flute")]), "Exported: /x/S - Flute.pdf");
        assert_eq!(told_parts(&[no("Flute"), ok("Oboe"), no("Horn")]), "Exported: /x/S - Oboe.pdf\nNot exported: Flute, Horn (no room)");
        assert_eq!(told_parts(&[no("Flute")]), "Not exported: Flute (no room)");
        assert_eq!(told_parts(&[score(Ok("/x/S.pdf".into())), ok("Flute"), ok("Oboe")]), "Exported: the score and 2 parts: /x/S.pdf ...");
        assert_eq!(told_parts(&[score(Ok("/x/S.pdf".into())), ok("Flute")]), "Exported: the score and 1 part: /x/S.pdf ...");
        assert_eq!(told_parts(&[score(Err("no room".into())), ok("Flute"), no("Oboe")]), "Exported: /x/S - Flute.pdf\nNot exported: the score, Oboe (no room)");
    }

    #[test]
    fn a_subset_from_its_facts() {
        for s in [Subset::Shown, Subset::Score, Subset::Parts, Subset::Chosen(vec!["Flute".into(), "Oboe 2".into()]), Subset::All] {
            assert_eq!(Subset::of(&s.facts()), s, "as said, and back");
        }
        assert_eq!(Subset::of(&json!({ "parts": true })), Subset::Parts, "Export every part...'s");
        assert_eq!(Subset::of(&json!({ "subset": "score", "parts": true })), Subset::Score, "the subset first");
        assert_eq!([Subset::of(&json!({})), Subset::of(&json!({ "subset": "what" }))], [Subset::Shown, Subset::Shown]);
        assert_eq!([Subset::Shown, Subset::Score, Subset::Parts, Subset::Chosen(vec![]), Subset::All].map(|s| s.per_part()), [false, false, true, true, true]);
    }

    #[test]
    fn what_was_typed() {
        let at = |t, pdf| asked(t, Can { pdf, png: pdf, video: false }).map(|(p, f)| (p.to_string(), f));
        let is = |p: &str, f: &str| Some((p.to_string(), f.to_string()));
        assert_eq!(at("C:/x/Score| SVG ", false), is("C:/x/Score", "svg"));
        assert_eq!(at("C:/x|y/Score.svg|png", true), is("C:/x|y/Score", "png"), "a file with a |, its extension let go");
        assert_eq!([at("C:/a.b/Score 1.2|svg", false), at("C:/a.b/Score|pdf", true)], [is("C:/a.b/Score 1.2", "svg"), is("C:/a.b/Score", "pdf")]);
        assert_eq!([at("C:/x/Score|pdf", false), at("C:/x/Score|doc", true), at("|svg", true), at("C:/x/Score|", true), at("Score", true)], [None, None, None, None, None]);
        let (all, mac) = (Can { pdf: true, png: true, video: true }, Can { pdf: true, png: true, video: false });
        assert_eq!((asked("C:/x/Score.mp4|video", all), asked("C:/x/Score|video", mac)), (Some(("C:/x/Score", "video".into())), None),
                   "a video only where one can be made");
        let linux = Can { png: true, ..Can::default() };
        assert_eq!((asked("C:/x/Score|png", linux), asked("C:/x/Score|pdf", linux)), (Some(("C:/x/Score", "png".into())), None), "PNG alone, as Linux's");
        assert_eq!([formats(mac), formats(linux), formats(Can::default())], ["pdf, png, svg or musicxml", "png, svg or musicxml", "svg or musicxml"]);
    }

    #[test]
    fn what_is_told() {
        assert_eq!(told(1, "/x/S", "svg"), "Exported: /x/S.svg");
        assert_eq!(told(3, "/x/S", "png"), "Exported: 3 PNG files: /x/S-1.png ...");
        assert_eq!(told(3, "/x/S", "pdf"), "Exported: /x/S.pdf");
    }

    #[test]
    fn a_glyph_as_text() {
        // (Leland at an em of 10: 40.24 tall, its cell's top 20.12 above its baseline)
        assert_eq!(glyphs_as_text("C 0.000 0.000 0.000 1.000\nE Leland 10.000 0 0 5.000 30.000 ee8080\n"),
                   "C 0.000 0.000 0.000 1.000\nT Leland 40.240 0 0 5.000 9.880 ee8080\n");
    }

    #[test]
    fn svg_brings_its_music_fonts() {
        assert_eq!([base64(b""), base64(b"M"), base64(b"Ma"), base64(b"Man"), base64(b"Many")], ["", "TQ==", "TWE=", "TWFu", "TWFueQ=="]);
        let s = svg(&Paper::default(), "E Leland 10.000 0 0 5.000 30.000 ee8080\n");
        assert!(s.contains("@font-face{font-family:\"Leland\";src:url(data:font/otf;base64,T1RUTw") && !s.contains("Leland Text"), "one it uses, alone");
        assert!(svg(&Paper::default(), "E Leland_Text 10.000 0 0 5.000 30.000 ee8080\n").contains("font-family:\"Leland Text\";src"));
        assert!(!svg(&Paper::default(), "T Arial 10.000 0 0 5.000 30.000 41\n").contains("<style>"));
        let s = svg(&Paper::default(), "T Edwin 10.000 1 0 5.000 30.000 41\n");
        assert!(s.contains("font-family:\"Edwin\";font-weight:bold;font-style:normal;src:url(data:font/otf;base64,T1RUTw") && s.matches("@font-face").count() == 1,
                "the text font's face it uses, alone: {}", &s[..s.len().min(300)]);
    }

    #[test]
    fn svg_of_ops() {
        let s = svg(&Paper::default(), "C 1.000 0.000 0.000 0.500\nR 1.000 2.000 3.000 4.000\nK 0.000 0.000 10.000 10.000\nT Times_New_Roman 22.148 1 0 5.000 6.000 413c42\nU\n");
        assert!(s.contains("<rect x=\"1.000\" y=\"2.000\" width=\"3.000\" height=\"4.000\" fill=\"rgb(255,0,0)\" fill-opacity=\"0.500\"/>"), "{s}");
        assert!(s.contains("font-family=\"Times New Roman\" font-size=\"20.000\" font-weight=\"bold\""), "{s}");
        assert!(s.contains(">A&lt;B</text>"), "{s}");
        assert!(s.contains("<g clip-path=\"url(#c1)\">") && s.contains("</g>"), "{s}");
        assert!(s.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"210.000mm\" height=\"297.000mm\""), "{s}");
    }
}
