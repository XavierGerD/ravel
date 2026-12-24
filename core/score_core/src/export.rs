//! The score exported (Score tab > Export): the pages as printed (render::export_pages, in points)
//! written as SVG files, or as the drawing list the macOS extension makes a PDF or PNG pages of
//! (reaper.ScoreEditor_Export); or its notation as MusicXML, for other programs (musicxml.rs). Was score/vector.lua's V.write_svg and V.write_list. And the export's
//! acts (docs/HOSTS.md phase 7 step 3, the nineteenth group; was Score Editor.lua's PV.export): what
//! REAPER's dialog asks, what was typed in it done, and the user told.

use std::fmt::Write;

use serde_json::{json, Value};

use crate::actions::{text, Act};
use crate::desk::Edits;
use crate::layout::Layout;
use crate::model::Measure;
use crate::pages::{Pages, Paper};
use crate::{musicxml, parts, project, unmeasured};
use crate::render::{self, Fonts};

const PT_MM: f64 = 72.0 / 25.4;

/// a face's ascent and descent per em (CoreText's), as REAPER sizes a gfx font (its ascent plus
/// descent the size asked for) and draws a text (its cell's top at y): for a glyph written as text
/// and for SVG (vector.lua's V.METRICS)
fn metrics(face: &str) -> (f64, f64) {
    match face {
        "Leland" => (2.012, 2.012),
        "Leland Text" => (0.8, 0.381),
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
fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for b in data.chunks(3) {
        let n = (b[0] as u32) << 16 | (*b.get(1).unwrap_or(&0) as u32) << 8 | *b.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { out.push(if i <= b.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }) }
    }
    out
}
/// the style that brings a drawing's music fonts along (none used: nothing)
fn font_faces(texts: &str) -> String {
    let used = |face: &str| texts.lines().any(|l| l.strip_prefix("T ").and_then(|l| l.split(' ').next()) == Some(face));
    let mut out = String::new();
    for (face, name, data) in [("Leland", "Leland", LELAND), ("Leland_Text", "Leland Text", LELAND_TEXT)] {
        if used(face) { let _ = writeln!(out, "@font-face{{font-family:\"{name}\";src:url(data:font/otf;base64,{})}}", base64(data)); }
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

/// the export written: fmt "svg" (path.svg for one page, else path-1.svg, path-2.svg...) or "list"
/// (the drawing list at path, for the macOS extension). Answers the files written.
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
        _ => Err(format!("no such format: {fmt}")),
    }
}

/// the formats asked for: with the macOS extension (pdf), else
fn formats(pdf: bool) -> &'static str { if pdf { "pdf, png, svg or musicxml" } else { "svg or musicxml" } }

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
    Ok(musicxml::write(a.staves, &musicxml::Score {
        bars: &bars, unmeasured: &unmeasured::among(a.h, &bars), tempos: &place.tempos, repeats: &place.repeats,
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
fn in_a_file(name: &str) -> String { name.chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).collect() }

/// what was typed ("file|format"): the file without its extension, the format (None: neither is one)
fn asked(typed: &str, pdf: bool) -> Option<(&str, String)> {
    let (path, fmt) = typed.rsplit_once('|')?;
    let fmt = fmt.trim_matches(|c| matches!(c, ' ' | '\t'..='\r')).to_ascii_lowercase();
    let fmt = if fmt == "xml" { "musicxml".into() } else { fmt };
    if path.is_empty() || !(fmt == "svg" || fmt == "musicxml" || pdf && (fmt == "pdf" || fmt == "png")) { return None }
    let bare = path.rsplit_once('.').filter(|(n, e)| !n.is_empty() && ["pdf", "png", "svg", "musicxml", "xml"].iter().any(|x| e.eq_ignore_ascii_case(x))).map_or(path, |p| p.0);
    Some((bare, fmt))
}

/// the file an export would write over: one of these (each without its extension), or the first page of
/// several
fn there(paths: impl Iterator<Item = String>, fmt: &str) -> Option<String> {
    let pages = matches!(fmt, "svg" | "png");
    paths.flat_map(|p| [Some(format!("{p}.{fmt}")), pages.then(|| format!("{p}-1.{fmt}"))]).flatten().find(|f| std::path::Path::new(f).exists())
}

/// the files written, as the notice names them
fn told(n: usize, path: &str, fmt: &str) -> String {
    if n == 1 || fmt == "pdf" { format!("Exported: {path}.{fmt}") }
    else { format!("Exported: {n} {} files: {path}-1.{fmt} ...", fmt.to_uppercase()) }
}

/// where a format's pages are written first: its own file, or the drawing list
fn first_file(path: &str, fmt: &str) -> String { if fmt == "svg" { format!("{path}.svg") } else if fmt == "musicxml" { path.into() } else { format!("{path}.scorelist.txt") } }

/// every part written (each one's name, its first file or why not), as the notice says it
fn told_parts(list: &[(String, Result<String, String>)]) -> String {
    let done: Vec<&String> = list.iter().filter_map(|e| e.1.as_ref().ok()).collect();
    let mut out = match done[..] { [] => String::new(), [one] => format!("Exported: {one}"), [first, ..] => format!("Exported: {} parts: {first} ...", done.len()) };
    let failed: Vec<&str> = list.iter().filter(|e| e.1.is_err()).map(|e| e.0.as_str()).collect();
    if let Some(Err(why)) = list.iter().map(|e| &e.1).find(|r| r.is_err()) {
        if !out.is_empty() { out += "\n" }
        out += &format!("Not exported: {} ({why})", failed.join(", "));
    }
    out
}

impl Edits<'_> {
    /// these acts by their names (None: another's). export (dir: where the project's files are, project: its
    /// file, pdf: the macOS extension can write PDF and PNG): the answer's run is export_ask, on what
    /// REAPER's dialog asks ({ title, captions, defaults, pdf }). export_to (typed: what it answered, pdf; sure: over
    /// files there, else asked first): SVG
    /// written; a PDF or PNG pages, their drawing list, and the answer's run is export_pages, on what the
    /// extension makes them of ({ list, out, fmt, path }). exported (n: the pages it wrote, and those): the list let go.
    /// parts (true): every instrument's part, a file each ("file - Flute"), whatever is shown; export_pages and
    /// exported have them all: files ({ name, list, out, n }), those that failed already with why
    pub(crate) fn export_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        let pdf = op.get("pdf").is_some_and(|v| v == true);
        let word = |k: &str| text(op, k).unwrap_or("");
        let every = op.get("parts").is_some_and(|v| v == true);
        match act {
            "export" => {
                let a = self.desk.act();
                if !a.shown || a.pages.is_none() { self.tell("There is no score to export."); return Some(Ok(false)) }
                let title = project::credits(a.h).into_iter().find(|c| c.0 == "title").and_then(|c| c.1).map(|t| String::from_utf8_lossy(&t).into_owned());
                let name = name_for(title.as_deref(), word("project"));
                let name = match parts::name(a.h).filter(|_| !every) { Some(p) => format!("{name} - {}", name_for(Some(&p), "")), None => name };
                // (separator=|: a folder's name may have a comma)
                self.script("export_ask", json!({ "title": if every { "Export every part" } else { "Export the score" }, "pdf": pdf, "parts": every,
                    "captions": format!("File ({}),Format: {},separator=|,extrawidth=320", if every { "each part's name is added" } else { "without its extension" }, formats(pdf)),
                    "defaults": format!("{}/{name}|{}", word("dir"), if pdf { "pdf" } else { "svg" }) }));
            }
            "export_to" => {
                let Some((path, fmt)) = asked(word("typed"), pdf) else {
                    self.desk.act().ed.say(&format!("Give a file and one of the formats ({}).", formats(pdf)));
                    return Some(Ok(false))
                };
                if op.get("sure").is_none_or(|v| v != true) {
                    let paths = if every {
                        match parts::all(self.desk.act().h, &in_a_file) { Ok(all) => all.iter().map(|(name, _)| format!("{path} - {name}")).collect(), Err(e) => return Some(Err(e)) }
                    } else { vec![path.to_string()] };
                    if let Some(file) = there(paths.into_iter(), &fmt) {
                        self.answer.insert("confirm".into(), json!({ "act": "export_to", "facts": { "typed": word("typed"), "pdf": pdf, "parts": every, "sure": true },
                                                                     "yes": "Replace", "text": format!("{file} is there already. Replace it?") }));
                        return Some(Ok(false))
                    }
                }
                if every { return Some(self.export_parts(path, &fmt).map(|_| false)) }
                let list = first_file(path, &fmt);
                let done = if fmt == "musicxml" { write_musicxml(&self.desk.act(), path) } else { self.desk.export(&list, if fmt == "svg" { "svg" } else { "list" }) };
                match done {
                    Err(e) => self.desk.act().ed.say(&format!("Export failed: {e}")),
                    Ok(files) if fmt == "svg" || fmt == "musicxml" => self.tell(&told(files.len(), path, &fmt)),
                    Ok(_) => self.script("export_pages", json!({ "list": list, "out": format!("{path}.{fmt}"), "fmt": fmt, "path": path })),
                }
            }
            "exported" if every => {
                let list: Vec<(String, Result<String, String>)> = op.get("files").and_then(Value::as_array).into_iter().flatten().map(|f| {
                    let word = |k: &str| text(f, k).unwrap_or("").to_string();
                    if let Some(why) = text(f, "why") { return (word("name"), Err(why.into())) }
                    let _ = std::fs::remove_file(word("list"));
                    let n = f.get("n").and_then(Value::as_u64).unwrap_or(0);
                    let out = word("out");
                    (word("name"), match n {
                        0 => Err("could the file be written?".into()),
                        n if n > 1 && word("fmt") == "png" => Ok(format!("{}-1.png", out.strip_suffix(".png").unwrap_or(&out))),
                        _ => Ok(out),
                    })
                }).collect();
                self.tell(&told_parts(&list));
            }
            "exported" => {
                let _ = std::fs::remove_file(word("list"));
                match op.get("n").and_then(Value::as_u64).unwrap_or(0) {
                    0 => self.tell("Export failed (could the file be written?)"),
                    n => self.tell(&told(n as usize, word("path"), word("fmt"))),
                }
            }
            _ => return None,
        }
        Some(Ok(false))
    }
    /// every part laid out and written, "path - Flute" each
    fn export_parts(&mut self, path: &str, fmt: &str) -> Result<(), String> {
        let a = self.desk.act();
        if !a.shown || a.pages.is_none() { self.tell("There is no score to export."); return Ok(()) }
        let all = parts::all(a.h, &in_a_file)?;
        let of = |name: &str| format!("{path} - {name}");
        let own = matches!(fmt, "svg" | "musicxml");
        let views: Vec<_> = all.iter().map(|(name, set)| (set.clone(), first_file(&of(name), fmt))).collect();
        let done = self.desk.export_views(&views, if own { fmt } else { "list" });
        if own {
            let list: Vec<_> = all.into_iter().zip(done).map(|((name, _), r)| (name, r.map(|f| f.into_iter().next().unwrap_or_default()))).collect();
            self.tell(&told_parts(&list));
            return Ok(())
        }
        let files: Vec<Value> = all.iter().zip(&views).zip(done).map(|(((name, _), (_, list)), r)| match r {
            Ok(_) => json!({ "name": name, "list": list, "out": format!("{}.{fmt}", of(name)), "fmt": fmt }),
            Err(why) => json!({ "name": name, "why": why }),
        }).collect();
        self.script("export_pages", json!({ "parts": true, "files": files }));
        Ok(())
    }
    pub(crate) fn script(&mut self, run: &str, on: Value) {
        self.answer.insert("run".into(), json!(run));
        self.answer.insert("on".into(), on);
    }
    fn tell(&mut self, what: &str) { let a = self.desk.act(); a.ed.notice(what, 6.0, a.h.now()) }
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
        let ok = |n: &str| (n.to_string(), Ok(format!("/x/S - {n}.pdf")));
        let no = |n: &str| (n.to_string(), Err("no room".to_string()));
        assert_eq!(told_parts(&[ok("Flute"), ok("Oboe")]), "Exported: 2 parts: /x/S - Flute.pdf ...");
        assert_eq!(told_parts(&[ok("Flute")]), "Exported: /x/S - Flute.pdf");
        assert_eq!(told_parts(&[no("Flute"), ok("Oboe"), no("Horn")]), "Exported: /x/S - Oboe.pdf\nNot exported: Flute, Horn (no room)");
        assert_eq!(told_parts(&[no("Flute")]), "Not exported: Flute (no room)");
    }

    #[test]
    fn what_was_typed() {
        let at = |t, pdf| asked(t, pdf).map(|(p, f)| (p.to_string(), f));
        let is = |p: &str, f: &str| Some((p.to_string(), f.to_string()));
        assert_eq!(at("C:/x/Score| SVG ", false), is("C:/x/Score", "svg"));
        assert_eq!(at("C:/x|y/Score.svg|png", true), is("C:/x|y/Score", "png"), "a file with a |, its extension let go");
        assert_eq!([at("C:/a.b/Score 1.2|svg", false), at("C:/a.b/Score|pdf", true)], [is("C:/a.b/Score 1.2", "svg"), is("C:/a.b/Score", "pdf")]);
        assert_eq!([at("C:/x/Score|pdf", false), at("C:/x/Score|doc", true), at("|svg", true), at("C:/x/Score|", true), at("Score", true)], [None, None, None, None, None]);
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
