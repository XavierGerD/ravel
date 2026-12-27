//! Instrument Setup and its MIDI Setup (Score tab): the two table dialogs drawn over the score
//! (Score Editor.lua's PV.setup_draw and PV.midi_draw, HOSTS.md phase 5). Each is a panel in the
//! middle of the score's area, the score dimmed behind it: a title, column titles, rows of cells
//! (some a group's title), scrolled when they don't fit, a hint and Done at its foot; MIDI Setup
//! has its profile's button under its title. Here: its layout, its drawing as shapes (colours by
//! name, paint.rs's) and where its cells are; setup_acts.rs gives each row's texts (read from the
//! project) and does what a press on a cell asks.

use serde_json::{json, Value};

use crate::render::Fonts;

const BOLD: i64 = b'b' as i64;

/// one cell of a row: its text (or a check box; with text too, the box before it), a radio button before its
/// text (on or not), its ink ("name": the text's colour; "warn": in yellow; "off": greyed; else grey, lighter
/// under the mouse), whether a press does anything, its text's indent (pixels)
struct Cell { text: String, ink: String, check: Option<bool>, radio: Option<bool>, enabled: bool, indent: f64 }
enum Row { Title(String), Cells(Vec<Cell>) }

struct Pen<'a> { out: Vec<Value>, fonts: &'a dyn Fonts }
impl Pen<'_> {
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: &str) { self.out.push(json!(["rect", x, y, w, h, c])) }
    fn dim(&mut self, x: f64, y: f64, w: f64, h: f64, a: f64) { self.out.push(json!(["rect", x, y, w, h, "black", a])) }
    fn rrect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, c: &str, fill: bool) { self.out.push(json!(["rrect", x, y, w, h, r, c, fill])) }
    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, c: &str) { self.out.push(json!(["line", x1, y1, x2, y2, c])) }
    fn measure(&self, s: &str, size: f64, bold: bool) -> (f64, f64) { self.fonts.measure("Arial", size, bold, false, s) }
    fn text(&mut self, x: f64, y: f64, s: &str, size: f64, c: &str, bold: bool) {
        if bold { self.out.push(json!(["text", x, y, s, size, c, "Arial", BOLD])) } else { self.out.push(json!(["text", x, y, s, size, c])) }
    }
    /// s cut to width w (whole characters), with "..." when cut
    fn fit(&self, s: &str, w: f64, size: f64, bold: bool) -> String {
        if self.measure(s, size, bold).0 <= w { return s.to_owned() }
        let mut t: Vec<char> = s.chars().collect();
        while !t.is_empty() && self.measure(&format!("{}...", t.iter().collect::<String>()), size, bold).0 > w { t.pop(); }
        format!("{}...", t.iter().collect::<String>())
    }
    /// a button, its label centred: filled with the accent (Done), else outlined
    fn button(&mut self, label: &str, x: f64, y: f64, w: f64, h: f64, r: f64, size: f64, hover: bool, accent: bool) {
        if accent {
            self.rrect(x, y, w, h, r, if hover { "accent_700" } else { "accent_800" }, true);
        } else {
            if hover { self.rrect(x, y, w, h, r, "accent_900", true) }
            self.rrect(x, y, w, h, r, "divider_bg", false);
        }
        let (tw, th) = self.measure(label, size, false);
        self.text(x + ((w - tw) / 2.0).floor(), y + ((h - th) / 2.0).floor(), label,
                  size, if accent { "accent_100" } else if hover { "accent_200" } else { "text" }, false);
    }
}

fn boxed(x: f64, y: f64, w: f64, h: f64) -> Value { json!({ "x": x, "y": y, "w": w, "h": h }) }

/// the dialog at this frame (JSON: scale, area = { x, y, w, h }, mouse = { x, y }, dim, margin,
/// row_h, head_h, foot_h (points), title, cols = { { id, label, width } }, button = { caption,
/// text } or none, rows = { { title } or { cells = { { text, ink, check, radio, enabled, indent } } } },
/// stripes, empty, first, hint, warn, range (with {a}, {b}, {n}, {hint}: the hint when the rows
/// don't all show, unless it warns), done: its button's label (Done), cancel: a button's before it): { draw,
/// cells = { { x, y, w, h, row, col } }, button, done, cancel, first, visible }
pub fn dialog(v: &Value, fonts: &dyn Fonts) -> Value {
    let num = |o: &Value, k: &str, d: f64| o.get(k).and_then(Value::as_f64).unwrap_or(d);
    let st = |o: &Value, k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let scale = num(v, "scale", 1.0).max(0.01);
    let p = |pt: f64| (pt * scale + 0.5).floor();
    let area = v.get("area").cloned().unwrap_or(Value::Null);
    let (left, top, aw, ah) = (num(&area, "x", 0.0), num(&area, "y", 0.0), num(&area, "w", 0.0), num(&area, "h", 0.0));
    let mouse = v.get("mouse").cloned().unwrap_or(Value::Null);
    let (mx, my) = (num(&mouse, "x", -1.0), num(&mouse, "y", -1.0));
    let cols: Vec<(String, String, f64)> = v.get("cols").and_then(Value::as_array).map_or(vec![], |a| a.iter().map(|c| {
        (c.get(0).and_then(Value::as_str).unwrap_or("").to_owned(), c.get(1).and_then(Value::as_str).unwrap_or("").to_owned(),
         c.get(2).and_then(Value::as_f64).unwrap_or(100.0))
    }).collect());
    let rows: Vec<Row> = v.get("rows").and_then(Value::as_array).map_or(vec![], |a| a.iter().map(|r| match r.get("title").and_then(Value::as_str) {
        Some(t) => Row::Title(t.to_owned()),
        None => Row::Cells(r.get("cells").and_then(Value::as_array).map_or(vec![], |cs| cs.iter().map(|c| Cell {
            text: st(c, "text"), ink: st(c, "ink"), check: c.get("check").and_then(Value::as_bool), radio: c.get("radio").and_then(Value::as_bool),
            enabled: c.get("enabled").and_then(Value::as_bool).unwrap_or(false), indent: num(c, "indent", 0.0),
        }).collect())),
    }).collect());
    let mut pen = Pen { out: Vec::new(), fonts };
    pen.dim(left, top, aw, ah, num(v, "dim", 0.45));
    let margin = p(num(v, "margin", 12.0));
    let (pad, row_h, head_h, foot_h) = (p(16.0), p(num(v, "row_h", 26.0)), p(num(v, "head_h", 64.0)), p(num(v, "foot_h", 48.0)));
    let total: f64 = cols.iter().map(|c| p(c.2)).sum::<f64>().max(1.0);
    let w = p(240.0).max((aw - 2.0 * margin).min(total + 2.0 * pad));
    let k = 1f64.min((w - 2.0 * pad) / total);       // (a narrow window: the columns narrower)
    let n = rows.len() as f64;
    let list_h = row_h.max((n * row_h).min(ah - 2.0 * margin - head_h - foot_h));
    let h = head_h + list_h + foot_h;
    let (x, y) = (left + ((aw - w) / 2.0).floor(), top + margin.max(((ah - h) / 2.0).floor()));
    let visible = 1f64.max((list_h / row_h).floor()) as usize;
    let first = (num(v, "first", 0.0).max(0.0) as usize).min(rows.len().saturating_sub(visible));
    let inside = |bx: f64, by: f64, bw: f64, bh: f64| mx >= bx && mx < bx + bw && my >= by && my < by + bh;

    pen.rrect(x, y, w, h, p(8.0), "bg", true);
    pen.rrect(x, y, w, h, p(8.0), "divider_bg", false);
    let title = pen.fit(&st(v, "title"), w - 2.0 * pad, p(17.0), true);
    pen.text(x + pad, y + p(12.0), &title, p(17.0), "text", true);
    let mut button = Value::Null;
    if let Some(b) = v.get("button").filter(|b| b.is_object()) {
        let size = p(14.0);
        let th = pen.measure("Ag", size, false).1;
        pen.text(x + pad, y + p(44.0) + ((p(24.0) - th) / 2.0).floor(), &st(b, "caption"), size, "neutral_500", false);
        let pw = p(220.0).min(w - 2.0 * pad - p(70.0));
        let (bx, by, bh) = (x + pad + p(70.0), y + p(44.0), p(24.0));
        let label = format!("{} \u{25BC}", pen.fit(&st(b, "text"), pw - p(30.0), size, false));
        pen.button(&label, bx, by, pw, bh, p(4.0), size, inside(bx, by, pw, bh), false);
        button = boxed(bx, by, pw, bh);
    }
    let size13 = p(13.0);
    let th = pen.measure("Ag", size13, false).1;
    let mut cx = x + pad;
    for c in &cols {                                  // the column titles
        let cw = (p(c.2) * k).floor();
        let t = pen.fit(&c.1, cw - p(8.0), size13, false);
        pen.text(cx + p(6.0), y + head_h - th - p(6.0), &t, size13, "neutral_500", false);
        cx += cw;
    }
    pen.line(x + pad, y + head_h - 1.0, x + w - pad, y + head_h - 1.0, "divider_bg");

    let size14 = p(14.0);
    let th = pen.measure("Ag", size14, false).1;
    if rows.is_empty() {
        let e = st(v, "empty");
        if !e.is_empty() { pen.text(x + pad + p(6.0), y + head_h + ((row_h - th) / 2.0).floor(), &e, size14, "neutral_400", false) }
    }
    let stripes = v.get("stripes").and_then(Value::as_bool).unwrap_or(false);
    let mut cells = Vec::new();
    for i in first..rows.len().min(first + visible) {
        let ry = y + head_h + (i - first) as f64 * row_h;
        match &rows[i] {
            Row::Title(t) => {                        // a group's title
                let tth = pen.measure("Ag", size13, true).1;
                pen.text(x + pad + p(6.0), ry + row_h - tth - p(3.0), t, size13, "accent_200", true);
            }
            Row::Cells(cs) => {
                if stripes && (i + 1) % 2 == 0 { pen.rect(x + pad, ry, w - 2.0 * pad, row_h, "surface") }
                let mut cx = x + pad;
                for (c, cell) in cols.iter().zip(cs) {
                    let cw = (p(c.2) * k).floor();
                    let hover = cell.enabled && inside(cx, ry, cw, row_h);
                    if hover { pen.rrect(cx + 1.0, ry + 1.0, cw - 2.0, row_h - 2.0, p(4.0), "accent_900", true) }
                    // (a check box alone: in the middle; one with text, or a radio button, before the text)
                    let b = p(14.0);
                    let mark = cell.check.map(|on| (on, false)).or(cell.radio.map(|on| (on, true)));
                    let alone = cell.text.is_empty() && cell.radio.is_none();
                    let bx = if alone { cx + ((cw - b) / 2.0).floor() } else { cx + p(6.0) + cell.indent };
                    if let Some((on, round)) = mark {
                        let by = ry + ((row_h - b) / 2.0).floor();
                        let ink = if !cell.enabled { "neutral_700" } else if on { "accent" } else { "neutral_500" };
                        if round {
                            pen.rrect(bx, by, b, b, b / 2.0, ink, false);
                            if on { let d = p(4.0); pen.rrect(bx + d, by + d, b - 2.0 * d, b - 2.0 * d, (b - 2.0 * d) / 2.0, ink, true) }
                        } else {
                            pen.rrect(bx, by, b, b, p(3.0), ink, on);
                            if on {
                                pen.line(bx + p(3.0), by + p(7.0), bx + p(6.0), by + p(10.0), "bg");
                                pen.line(bx + p(6.0), by + p(10.0), bx + p(11.0), by + p(4.0), "bg");
                            }
                        }
                    }
                    if !alone {
                        let ink = match cell.ink.as_str() { "name" => "text", "warn" => "yellow", "off" => "neutral_600", _ if hover => "accent_200", _ => "neutral_300" };
                        let tx = if mark.is_some() { bx + b + p(6.0) } else { cx + p(6.0) + cell.indent };
                        let t = pen.fit(&cell.text, cx + cw - p(6.0) - tx, size14, false);
                        pen.text(tx, ry + ((row_h - th) / 2.0).floor(), &t, size14, ink, false);
                    }
                    if cell.enabled { cells.push(json!({ "x": cx, "y": ry, "w": cw, "h": row_h, "row": i + 1, "col": c.0 })) }
                    cx += cw;
                }
            }
        }
    }

    let fy = y + head_h + list_h;
    pen.line(x + pad, fy, x + w - pad, fy, "divider_bg");
    let warn = v.get("warn").and_then(Value::as_bool).unwrap_or(false);
    let mut hint = st(v, "hint");
    let range = st(v, "range");
    if rows.len() > visible && !warn && !range.is_empty() {
        hint = range.replace("{a}", &(first + 1).to_string()).replace("{b}", &(first + visible).to_string())
                    .replace("{n}", &rows.len().to_string()).replace("{hint}", &hint);
    }
    let done = v.get("done").and_then(Value::as_str).unwrap_or("Done");
    let (bw, bh) = (pen.measure(done, size14, false).0 + p(28.0), p(26.0));
    let (bx, by) = (x + w - pad - bw, fy + ((foot_h - bh) / 2.0).floor());
    let mut left = bx;
    let cancel = match v.get("cancel").and_then(Value::as_str) {
        Some(label) => {
            let cw = pen.measure(label, size14, false).0 + p(28.0);
            left = bx - p(8.0) - cw;
            pen.button(label, left, by, cw, bh, p(4.0), size14, inside(left, by, cw, bh), false);
            boxed(left, by, cw, bh)
        }
        None => Value::Null,
    };
    let size12 = p(12.0);
    let hh = pen.measure(&hint, size12, false).1;
    let t = pen.fit(&hint, (left - x - pad - p(12.0)).min(w - 2.0 * pad - p(90.0)), size12, false);
    pen.text(x + pad, fy + ((foot_h - hh) / 2.0).floor(), &t, size12, if warn { "yellow" } else { "neutral_500" }, false);
    pen.button(done, bx, by, bw, bh, p(4.0), size14, inside(bx, by, bw, bh), true);
    json!({ "draw": pen.out, "cells": cells, "button": button, "done": boxed(bx, by, bw, bh), "cancel": cancel, "first": first, "visible": visible })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::MockFonts;

    fn rows(n: usize) -> Value {
        Value::Array((0..n).map(|i| json!({ "cells": [{ "check": i % 2 == 0, "enabled": true }, { "text": format!("Track {i}"), "ink": "name", "enabled": true }] })).collect())
    }
    fn frame(n: usize, first: i64, mouse: (f64, f64)) -> Value {
        dialog(&json!({ "scale": 1, "area": { "x": 0, "y": 30, "w": 800, "h": 400 }, "mouse": { "x": mouse.0, "y": mouse.1 },
                        "title": "Instrument Setup", "cols": [["shown", "Shown", 56], ["name", "Instrument", 180]],
                        "rows": rows(n), "stripes": true, "first": first, "hint": "Click a setting.", "range": "Instruments {a}-{b} of {n}" }),
               &MockFonts)
    }

    #[test]
    fn rows_scrolled_and_kept_in_range() {
        let r = frame(40, 100, (-1.0, -1.0));
        let (first, visible) = (r["first"].as_u64().unwrap() as usize, r["visible"].as_u64().unwrap() as usize);
        assert!(visible < 40 && first == 40 - visible, "{first} {visible}");
        let texts: Vec<&str> = r["draw"].as_array().unwrap().iter().filter(|o| o[0] == "text").filter_map(|o| o[3].as_str()).collect();
        assert!(texts.contains(&format!("Instruments {}-40 of 40", first + 1).as_str()), "{texts:?}");
        assert!(texts.contains(&"Track 39") && !texts.contains(&"Track 0"), "{texts:?}");
        assert_eq!(r["cells"].as_array().unwrap().len(), 2 * visible);
    }

    #[test]
    fn a_cell_under_the_mouse_and_done() {
        let r = frame(3, 0, (-1.0, -1.0));
        let c = &r["cells"].as_array().unwrap()[3];   // (row 2's name)
        assert_eq!((c["row"].as_u64(), c["col"].as_str()), (Some(2), Some("name")));
        let (cx, cy) = (c["x"].as_f64().unwrap() + 5.0, c["y"].as_f64().unwrap() + 5.0);
        let r = frame(3, 0, (cx, cy));
        let draw = r["draw"].as_array().unwrap();
        assert!(draw.iter().any(|o| o[0] == "rrect" && o[6] == "accent_900"), "hover");
        let texts: Vec<&str> = draw.iter().filter(|o| o[0] == "text").filter_map(|o| o[3].as_str()).collect();
        assert!(texts.contains(&"Click a setting.") && texts.contains(&"Done"), "{texts:?}");
        assert!(r["done"]["w"].as_f64().unwrap() > 28.0);
    }

    #[test]
    fn text_cut_to_its_cell() {
        let pen = Pen { out: vec![], fonts: &MockFonts };
        let long = "A very long instrument name indeed, far too long";
        let t = pen.fit(long, 80.0, 14.0, false);
        assert!(t.ends_with("...") && pen.measure(&t, 14.0, false).0 <= 80.0 && t.len() < long.len(), "{t}");
        assert_eq!(pen.fit("Fl.", 80.0, 14.0, false), "Fl.");
    }
}
