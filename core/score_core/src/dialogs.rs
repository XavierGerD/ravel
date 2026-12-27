//! What the editor shows under its toolbar, over the score (Score Editor.lua, HOSTS.md phase 5): a
//! banner (a message with its OK, a question with its yes and Cancel, recording rubato's) and a
//! dialog in the view (PV.input: its title with OK and Cancel, a row to each field, the problem its
//! OK answered). Here their layout and drawing as shapes (colours by name: paint.rs's; "mix:a:b:t"
//! a colour between two of the theme's, t of the way, "divider" the theme's divider amount), what
//! can be clicked, and the character a press in a field puts the caret before. Typing into a field
//! is field.rs's. And the notices over the score (PV.notices, phase 6 step 16): the note input's
//! hint at the mouse, that a newer version was installed, recording rubato's banners or a short
//! notice, a message where the score would be, the zoom.

use serde_json::{json, Value};

use crate::render::Fonts;

struct Pen<'a> { out: Vec<Value>, fonts: &'a dyn Fonts, scale: f64 }
impl Pen<'_> {
    fn p(&self, v: f64) -> f64 { (v * self.scale + 0.5).floor() }
    fn measure(&self, s: &str, size: f64) -> (f64, f64) { self.fonts.measure("Arial", size, false, false, s) }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: &str) { self.out.push(json!(["rect", x, y, w, h, c])) }
    fn frame(&mut self, x: f64, y: f64, w: f64, h: f64, c: &str) { self.out.push(json!(["frame", x, y, w, h, c])) }
    fn rrect(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, c: &str, fill: bool) { self.out.push(json!(["rrect", x, y, w, h, r, c, fill])) }
    fn text(&mut self, x: f64, y: f64, s: &str, size: f64, c: &str) { self.out.push(json!(["text", x, y, s, size, c])) }
    /// text cut into lines no wider than max_w at a word's end (its paragraphs kept): the lines and
    /// the widest (PV.wrap_text)
    fn wrap(&self, text: &str, max_w: f64, size: f64) -> (Vec<String>, f64) {
        let (mut lines, mut widest) = (Vec::new(), 0f64);
        for para in text.split('\n') {
            let mut line: Option<String> = None;
            for word in para.split_whitespace() {
                let longer = match &line { Some(l) => format!("{l} {word}"), None => word.to_owned() };
                if line.is_some() && self.measure(&longer, size).0 > max_w {
                    let l = line.take().unwrap();
                    widest = widest.max(self.measure(&l, size).0);
                    lines.push(l);
                    line = Some(word.to_owned());
                } else {
                    line = Some(longer);
                }
            }
            let l = line.unwrap_or_default();
            widest = widest.max(self.measure(&l, size).0);
            lines.push(l);
        }
        (lines, widest)
    }
    /// a button on a banner or dialog (chrome_button): its ground darker under the mouse, outlined;
    /// its label at 13 points
    fn button(&mut self, label: &str, x: f64, y: f64, w: f64, h: f64, hover: bool, ground: &str) {
        let r = self.p(4.0);
        self.rrect(x, y, w, h, r, if hover { "neutral_900" } else { ground }, true);
        self.rrect(x, y, w, h, r, &format!("mix:{ground}:text:divider"), false);
        let size = self.p(13.0);
        self.text(x + self.p(7.0), y + (h - size) / 2.0, label, size, "neutral_200");
    }
}

/// s's first n characters
fn first_chars(s: &str, n: usize) -> &str { s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i]) }

fn mouse(v: &Value) -> (f64, f64) {
    let m = v.get("mouse");
    (m.and_then(|m| m.get("x")).and_then(Value::as_f64).unwrap_or(-1.0), m.and_then(|m| m.get("y")).and_then(Value::as_f64).unwrap_or(-1.0))
}
fn num(v: &Value, k: &str, d: f64) -> f64 { v.get(k).and_then(Value::as_f64).unwrap_or(d) }
fn text<'a>(v: &'a Value, k: &str) -> &'a str { v.get(k).and_then(Value::as_str).unwrap_or("") }

/// the buttons' labels and widths at 13 points (each with 14 pixels of room), and their total with
/// 6 pixels after each
fn buttons(pen: &Pen, list: &[(String, String)]) -> (Vec<f64>, f64) {
    let size = pen.p(13.0);
    let widths: Vec<f64> = list.iter().map(|b| pen.measure(&b.1, size).0 + pen.p(14.0)).collect();
    let total = widths.iter().map(|w| w + pen.p(6.0)).sum();
    (widths, total)
}

/// a banner under the toolbar (JSON: scale, x, y: its corner, w: the window's width, mouse, text,
/// bg, fg (colours' names), buttons = { { id, label } }): its text wrapped to the window, its
/// buttons beside its first line. { draw, buttons = { { id, x, y, w, h } } }
pub fn banner(v: &Value, fonts: &dyn Fonts) -> Value {
    let mut pen = Pen { out: Vec::new(), fonts, scale: num(v, "scale", 1.0).max(0.01) };
    let (x0, y0, ww) = (num(v, "x", 0.0), num(v, "y", 0.0), num(v, "w", 800.0));
    let (mx, my) = mouse(v);
    let (bg, fg) = (text(v, "bg"), text(v, "fg"));
    let list: Vec<(String, String)> = v.get("buttons").and_then(Value::as_array).map_or(vec![], |a| a.iter().map(|b| {
        (b.get(0).and_then(Value::as_str).unwrap_or("").to_owned(), b.get(1).and_then(Value::as_str).unwrap_or("").to_owned())
    }).collect());
    let (widths, bw) = buttons(&pen, &list);
    let size = pen.p(14.0);
    let (lines, tw) = pen.wrap(text(v, "text"), pen.p(160.0).max(ww - x0 - pen.p(38.0) - bw), size);
    let th = pen.measure(&lines[0], size).1;
    let row = (th + pen.p(10.0)).max(pen.p(26.0));
    let h = row + (lines.len() - 1) as f64 * th;
    pen.rect(x0, y0, tw + pen.p(38.0) + bw, h, bg);
    for (i, line) in lines.iter().enumerate() {
        pen.text(x0 + pen.p(12.0), y0 + (row - th) / 2.0 + i as f64 * th, line, size, fg);
    }
    let mut x = x0 + pen.p(26.0) + tw;
    let mut hits = Vec::new();
    for (b, w) in list.iter().zip(widths) {
        let (y, bh) = (y0 + pen.p(3.0), row - pen.p(6.0));
        pen.button(&b.1, x, y, w, bh, mx >= x && mx < x + w && my >= y && my < y + bh, bg);
        hits.push(json!({ "id": b.0, "x": x, "y": y, "w": w, "h": bh }));
        x += w + pen.p(6.0);
    }
    json!({ "draw": pen.out, "buttons": hits })
}

/// a popup in the middle of the room (JSON: scale, x, y: the room's corner, w, h: its far edges, mouse, title,
/// text, buttons = { { id, label } }): its title, its text wrapped under it, its buttons at its foot, on the
/// right. { draw, buttons = { { id, x, y, w, h } } }
pub fn popup(v: &Value, fonts: &dyn Fonts) -> Value {
    let mut pen = Pen { out: Vec::new(), fonts, scale: num(v, "scale", 1.0).max(0.01) };
    let (x0, y0, x1, y1) = (num(v, "x", 0.0), num(v, "y", 0.0), num(v, "w", 800.0), num(v, "h", 600.0));
    let (mx, my) = mouse(v);
    let (bg, fg) = ("accent_900", "accent_100");
    let list: Vec<(String, String)> = v.get("buttons").and_then(Value::as_array).map_or(vec![], |a| a.iter().map(|b| {
        (b.get(0).and_then(Value::as_str).unwrap_or("").to_owned(), b.get(1).and_then(Value::as_str).unwrap_or("").to_owned())
    }).collect());
    let (widths, bw) = buttons(&pen, &list);
    let bw = bw - pen.p(6.0);                                     // (no room after the last)
    let (pad, size, tsize) = (pen.p(18.0), pen.p(14.0), pen.p(16.0));
    let title = text(v, "title");
    let (tw, th) = fonts.measure("Arial", tsize, true, false, title);
    // (no wider than 420 points, nor than the room less a margin each side)
    let most = pen.p(420.0).min(x1 - x0 - 2.0 * pen.p(24.0) - 2.0 * pad).max(pen.p(160.0));
    let (lines, widest) = pen.wrap(text(v, "text"), most, size);
    let lh = pen.measure("Ag", size).1;
    let bh = pen.p(26.0);
    // (a progress bar under the text: how far, 0 to 1)
    let progress = v.get("progress").and_then(Value::as_f64).map(|f| f.clamp(0.0, 1.0));
    let bar = if progress.is_some() { pen.p(8.0) + pen.p(14.0) } else { 0.0 };
    let inner = widest.max(tw).max(bw).max(pen.p(if progress.is_some() { 360.0 } else { 240.0 }));
    let (w, h) = (inner + 2.0 * pad, pad + th + pen.p(10.0) + lines.len() as f64 * lh + bar + pen.p(18.0) + bh + pad);
    let x = (x0 + (x1 - x0 - w) / 2.0).max(x0).floor();
    let y = (y0 + (y1 - y0 - h) / 2.0).max(y0 + pen.p(8.0)).floor();
    let r = pen.p(8.0);
    pen.rrect(x, y, w, h, r, bg, true);
    pen.rrect(x, y, w, h, r, "accent_700", false);
    pen.out.push(json!(["text", x + pad, y + pad, title, tsize, "text", "Arial", b'b']));
    for (i, line) in lines.iter().enumerate() {
        pen.text(x + pad, y + pad + th + pen.p(10.0) + i as f64 * lh, line, size, fg);
    }
    if let Some(f) = progress {
        let (by, bh) = (y + pad + th + pen.p(10.0) + lines.len() as f64 * lh + pen.p(14.0), pen.p(8.0));
        pen.rrect(x + pad, by, inner, bh, bh / 2.0, "accent_700", true);
        if f > 0.0 { pen.rrect(x + pad, by, (inner * f).max(bh), bh, bh / 2.0, "accent_300", true) }
    }
    let (mut bx, by) = (x + w - pad - bw, y + h - pad - bh);
    let mut hits = Vec::new();
    for (b, bw) in list.iter().zip(widths) {
        pen.button(&b.1, bx, by, bw, bh, mx >= bx && mx < bx + bw && my >= by && my < by + bh, bg);
        hits.push(json!({ "id": b.0, "x": bx, "y": by, "w": bw, "h": bh }));
        bx += bw + pen.p(6.0);
    }
    json!({ "draw": pen.out, "buttons": hits })
}

/// a dialog in the view (JSON: scale, x, y: its corner, w: the window's width, mouse, title,
/// fields = { { label, text, caret, anchor, extra } } (caret, anchor: characters), focus, error):
/// its title with OK and Cancel beside it, a row to each field (its label, its box: the focused
/// one's selection and caret), the problem under them. { draw, hits = { { id = "ok" / "cancel" /
/// "field", k, x, y, w, h, tx } } } (tx: where a field's text starts)
pub fn dialog(v: &Value, fonts: &dyn Fonts) -> Value {
    let mut pen = Pen { out: Vec::new(), fonts, scale: num(v, "scale", 1.0).max(0.01) };
    let (x0, y0, ww) = (num(v, "x", 0.0), num(v, "y", 0.0), num(v, "w", 800.0));
    let (mx, my) = mouse(v);
    let (bg, fg) = ("accent_900", "accent_100");
    let (pad, gap) = (pen.p(12.0), pen.p(10.0));
    let list = vec![("ok".to_owned(), "OK (Enter)".to_owned()), ("cancel".to_owned(), "Cancel (Esc)".to_owned())];
    let (widths, bw) = buttons(&pen, &list);
    let size = pen.p(14.0);
    let th = pen.measure("Ag", size).1;
    let row = (th + pen.p(10.0)).max(pen.p(26.0));
    let fields: Vec<&Value> = v.get("fields").and_then(Value::as_array).map_or(vec![], |a| a.iter().collect());
    let focus = num(v, "focus", 1.0) as usize;
    let (mut lw, mut fw) = (0f64, 0f64);
    for f in &fields {
        lw = lw.max(pen.measure(text(f, "label"), size).0);
        fw = fw.max(pen.p(220.0 + num(f, "extra", 0.0))).max(pen.measure(text(f, "text"), size).0 + pen.p(16.0));
    }
    fw = fw.min(pen.p(120.0).max(ww - x0 - 2.0 * pad - lw - gap));
    let title = text(v, "title");
    let inner = (lw + gap + fw).max(pen.measure(title, size).0 + pen.p(20.0) + bw);
    let problem = match v.get("error").and_then(Value::as_str) { Some(e) => pen.wrap(e, inner, size).0, None => vec![] };
    let w = inner + 2.0 * pad;
    let h = row + fields.len() as f64 * row + problem.len() as f64 * th + pen.p(8.0);
    pen.rect(x0, y0, w, h, bg);
    pen.text(x0 + pad, y0 + (row - th) / 2.0, title, size, fg);
    let mut hits = Vec::new();
    let mut bx = x0 + w - pad - bw + pen.p(6.0);
    for (b, bw1) in list.iter().zip(widths) {
        let (by, bh) = (y0 + pen.p(3.0), row - pen.p(6.0));
        pen.button(&b.1, bx, by, bw1, bh, mx >= bx && mx < bx + bw1 && my >= by && my < by + bh, bg);
        hits.push(json!({ "id": b.0, "x": bx, "y": by, "w": bw1, "h": bh }));
        bx += bw1 + pen.p(6.0);
    }
    for (i, f) in fields.iter().enumerate() {
        let k = i + 1;
        let y = y0 + row * k as f64;
        pen.text(x0 + pad, y + (row - th) / 2.0, text(f, "label"), size, fg);
        let (fx, fy, fh) = (x0 + pad + lw + gap, y + pen.p(2.0), row - pen.p(4.0));
        pen.rect(fx, fy, fw, fh, "surface");
        pen.frame(fx, fy, fw, fh, if k == focus { "accent" } else { "mix:accent_900:text:divider" });
        let (tx, ty) = (fx + pen.p(6.0), y + (row - th) / 2.0);
        let s = text(f, "text");
        let (caret, anchor) = (num(f, "caret", 0.0) as usize, num(f, "anchor", 0.0) as usize);
        if k == focus && caret != anchor {           // (the selection)
            let (a, b) = (caret.min(anchor), caret.max(anchor));
            let (sa, sb) = (pen.measure(first_chars(s, a), size).0, pen.measure(first_chars(s, b), size).0);
            pen.rect(tx + sa, ty, sb - sa, th, "mix:surface:accent:0.45");
        }
        pen.text(tx, ty, s, size, "text");
        if k == focus {                              // (the caret)
            let cw = 1f64.max(pen.p(1.0));
            pen.rect(tx + pen.measure(first_chars(s, caret), size).0, ty, cw, th, "text");
        }
        hits.push(json!({ "id": "field", "k": k, "x": fx, "y": fy, "w": fw, "h": fh, "tx": tx }));
    }
    for (i, line) in problem.iter().enumerate() {
        pen.text(x0 + pad, y0 + row * (fields.len() + 1) as f64 + i as f64 * th, line, size, "red");
    }
    json!({ "draw": pen.out, "hits": hits })
}

/// the character boundary nearest `at` (x) in a field's text drawn from tx at 14 points (JSON:
/// scale, text, tx, at): how many characters before it
pub fn caret_at(v: &Value, fonts: &dyn Fonts) -> usize {
    let pen = Pen { out: Vec::new(), fonts, scale: num(v, "scale", 1.0).max(0.01) };
    let (s, tx, x) = (text(v, "text"), num(v, "tx", 0.0), num(v, "at", 0.0));
    let size = pen.p(14.0);
    let (mut best, mut best_d) = (0, (x - tx).abs());
    for n in 1..=s.chars().count() {
        let d = (x - tx - pen.measure(first_chars(s, n), size).0).abs();
        if d < best_d { best = n; best_d = d }
    }
    best
}

/// a short notice under the toolbar at y (its text at 14 points, on bg): its height
fn notice(pen: &mut Pen, x0: f64, y: f64, msg: &str, bg: &str, fg: &str) -> f64 {
    let size = pen.p(14.0);
    let (w, h) = pen.measure(msg, size);
    pen.rect(x0, y, w + pen.p(24.0), h + pen.p(10.0), bg);
    pen.text(x0 + pen.p(12.0), y + pen.p(5.0), msg, size, fg);
    h
}

/// the notices over the score (JSON: scale, x, y: the score's corner (the gutter's width, the
/// toolbar's height), w, h: the window's size, mouse; hint: the note input's (its name at the
/// mouse); updated: a newer version installed; banner: { text, bg, fg, buttons } (recording
/// rubato's: banner()'s), else notice: a short one's text; message: one where the score would be
/// (gutter: past the gutter), zoom: the staff space's zoom, right and bottom: the scrollbars' room by it). { draw, buttons } (the banner's)
pub fn notices(v: &Value, fonts: &dyn Fonts) -> Value {
    let mut pen = Pen { out: Vec::new(), fonts, scale: num(v, "scale", 1.0).max(0.01) };
    let (x0, y0, ww, wh) = (num(v, "x", 0.0), num(v, "y", 0.0), num(v, "w", 800.0), num(v, "h", 600.0));
    let (mx, my) = mouse(v);
    if let Some(hint) = v.get("hint").and_then(Value::as_str) {
        let size = pen.p(13.0);
        let (x, y) = (mx + pen.p(14.0), my - pen.p(18.0));
        pen.text(x, y, hint, size, "accent_700");
    }
    let updated = v.get("updated").and_then(Value::as_bool).unwrap_or(false);
    let mut top = y0;
    if updated {
        let h = notice(&mut pen, x0, y0, "The Score Editor was updated: close it and open it again to use the new version.",
                       "accent_900", "accent_100");
        top = y0 + h + pen.p(14.0);
    }
    let mut hits = json!([]);
    if let Some(b) = v.get("banner").filter(|b| b.is_object()) {
        let mut spec = b.clone();
        for k in ["scale", "x", "y", "w", "mouse"] { spec[k] = v.get(k).cloned().unwrap_or(Value::Null) }
        let r = banner(&spec, fonts);
        if let Some(d) = r["draw"].as_array() { pen.out.extend(d.iter().cloned()) }
        hits = r["buttons"].clone();
    } else if let Some(n) = v.get("notice").and_then(Value::as_str) {
        notice(&mut pen, x0, top, n, "accent_900", "accent_100");
    }
    if let Some(m) = v.get("message").and_then(Value::as_str) {
        let x = if v.get("gutter").and_then(Value::as_bool).unwrap_or(false) { x0 } else { 0.0 };
        let size = pen.p(15.0);
        pen.text(x + pen.p(20.0), y0 + pen.p(20.0), m, size, "grey_30");
    }
    if let Some(z) = v.get("zoom").and_then(Value::as_f64) {
        let size = pen.p(13.0);
        let label = format!("Zoom: {z:.2}");
        let (tw, th) = pen.measure(&label, size);
        let (pad_x, pad_y) = (pen.p(8.0), pen.p(5.0));
        let (w, h) = ((tw + 2.0 * pad_x).floor(), (th + 2.0 * pad_y).floor());
        let x = (x0 + pen.p(8.0)).max(ww - num(v, "right", 0.0) - w - pen.p(10.0));
        let y = (y0 + pen.p(8.0)).max(wh - num(v, "bottom", 0.0) - h - pen.p(10.0));
        pen.out.push(json!(["rect", x, y, w, h, "surface", 0.94]));
        for (rx, ry, rw, rh) in [(x, y, w, 1.0), (x, y + h - 1.0, w, 1.0), (x, y, 1.0, h), (x + w - 1.0, y, 1.0, h)] {
            pen.rect(rx, ry, rw, rh, "divider");
        }
        pen.text(x + pad_x, y + ((h - th) / 2.0).floor(), &label, size, "neutral_300");
    }
    json!({ "draw": pen.out, "buttons": hits })
}

/// the tests' (ScoreCore_Dialogs), by its op, as a Lua chunk: a banner; MIDI Setup's rules
pub fn run_lua(v: &Value, fonts: &dyn Fonts) -> Result<String, String> {
    match text(v, "op") {
        "banner" => Ok(crate::wire::lua(&banner(v, fonts))),
        "midi_rules" => crate::midi_rules::run_lua(v),                       // (MIDI Setup's rules: midi_rules.rs)
        op => Err(format!("dialogs: no op {op:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::MockFonts;

    fn texts(r: &Value) -> Vec<String> { r["draw"].as_array().unwrap().iter().filter(|o| o[0] == "text").map(|o| o[3].as_str().unwrap().to_owned()).collect() }

    #[test]
    fn a_popup_in_the_middle_of_its_room() {
        let spec = |w: f64| json!({ "scale": 1, "x": 80, "y": 94, "w": w, "h": 600, "title": "Update available",
                                    "text": "Ravel 0.2.0 is out. You have 0.1.1.", "buttons": [["said_yes", "Download (Enter)"], ["said_no", "Cancel (Esc)"]],
                                    "mouse": { "x": -1, "y": -1 } });
        let r = popup(&spec(900.0), &MockFonts);
        let b = &r["draw"][0];
        assert_eq!(b[0], "rrect");
        let n = |i: usize| b[i].as_f64().unwrap();
        let (x, y, w, h) = (n(1), n(2), n(3), n(4));
        assert!(((x + w / 2.0) - (80.0 + 900.0) / 2.0).abs() <= 1.0 && ((y + h / 2.0) - (94.0 + 600.0) / 2.0).abs() <= 1.0, "centred: {x} {y} {w} {h}");
        assert_eq!(texts(&r), ["Update available", "Ravel 0.2.0 is out. You have 0.1.1.", "Download (Enter)", "Cancel (Esc)"]);
        let hits = r["buttons"].as_array().unwrap();
        let last = &hits[1];
        assert!((last["x"].as_f64().unwrap() + last["w"].as_f64().unwrap() - (x + w - 18.0)).abs() < 0.5, "its buttons on the right");
        assert!(last["y"].as_f64().unwrap() + last["h"].as_f64().unwrap() <= y + h, "...at its foot, inside it");
        // a narrow room: its text wrapped, the box kept in it
        let r = popup(&spec(400.0), &MockFonts);
        let b = &r["draw"][0];
        assert!(b[1].as_f64().unwrap() >= 80.0 && b[1].as_f64().unwrap() + b[3].as_f64().unwrap() <= 400.0 + 1.0, "{b}");
        // with a progress bar: its track, and as much of it filled, between the text and the buttons
        let mut with = spec(900.0);
        with["progress"] = json!(0.25);
        let r = popup(&with, &MockFonts);
        let bars: Vec<&Value> = r["draw"].as_array().unwrap().iter().filter(|o| o[0] == "rrect" && o[7] == true).skip(1).take(2).collect();
        let n = |o: &Value, i: usize| o[i].as_f64().unwrap();
        assert_eq!((bars[0][6].clone(), bars[1][6].clone()), (json!("accent_700"), json!("accent_300")));
        assert!((n(bars[1], 3) - n(bars[0], 3) / 4.0).abs() < 0.5 && n(bars[0], 2) + n(bars[0], 4) < r["buttons"][0]["y"].as_f64().unwrap(), "{bars:?}");
        assert!(n(&r["draw"][0], 4) > n(&popup(&spec(900.0), &MockFonts)["draw"][0], 4), "the box taller for it");
    }

    #[test]
    fn a_banner_wrapped_with_its_buttons() {
        let r = banner(&json!({ "scale": 1, "x": 0, "y": 30, "w": 300, "text": "one two three four five six seven eight nine ten",
                                "bg": "accent_900", "fg": "accent_100", "buttons": [["said_ok", "OK"]], "mouse": { "x": -1, "y": -1 } }), &MockFonts);
        let t = texts(&r);
        assert!(t.len() > 2 && t.last().unwrap() == "OK", "{t:?}");
        assert_eq!(t[..t.len() - 1].join(" "), "one two three four five six seven eight nine ten");
        let b = &r["buttons"][0];
        assert_eq!(b["id"], "said_ok");
        assert_eq!(b["y"].as_f64(), Some(33.0));
    }

    #[test]
    fn the_notices() {
        let v = json!({ "scale": 1, "x": 120, "y": 30, "w": 800, "h": 600, "mouse": { "x": 400, "y": 300 }, "hint": "C4",
                        "updated": true, "notice": "Copied.", "message": "No score.", "gutter": true, "zoom": 9 });
        let r = notices(&v, &MockFonts);
        assert_eq!(texts(&r), ["C4", "The Score Editor was updated: close it and open it again to use the new version.",
                               "Copied.", "No score.", "Zoom: 9.00"]);
        let d = r["draw"].as_array().unwrap();
        let at = |s: &str| d.iter().find(|o| o[0] == "text" && o[3] == s).map(|o| (o[1].as_f64().unwrap(), o[2].as_f64().unwrap())).unwrap();
        assert_eq!(at("C4"), (414.0, 282.0));
        assert_eq!(at("Copied."), (132.0, 30.0 + 14.0 + 14.0 + 5.0), "under the updated notice");
        assert_eq!(at("No score."), (140.0, 50.0));
        // the zoom: "Zoom: 9.00" at 13 px is 65 x 13 (MockFonts), 81 x 23 with its padding, in the corner
        assert_eq!(at("Zoom: 9.00"), (800.0 - 81.0 - 10.0 + 8.0, 600.0 - 23.0 - 10.0 + 5.0));
        assert!(d.iter().any(|o| o[0] == "rect" && o[5] == "surface" && o[6].as_f64() == Some(0.94)));
        let r = notices(&json!({ "scale": 1, "x": 120, "y": 30, "w": 800, "h": 600, "notice": "Not shown.",
                                 "banner": { "text": "Recording.", "bg": "red_900", "fg": "red", "buttons": [["rb_done", "Done"]] } }), &MockFonts);
        assert_eq!(texts(&r), ["Recording.", "Done"], "a banner in the notice's place");
        assert_eq!(r["buttons"][0]["id"], "rb_done");
        assert_eq!(texts(&notices(&json!({ "message": "No score." }), &MockFonts)), ["No score."]);
    }

    #[test]
    fn a_dialog_its_fields_and_caret() {
        let v = json!({ "scale": 1, "x": 0, "y": 30, "w": 900, "title": "Name", "focus": 1, "error": "Give it a name.",
                        "fields": [{ "label": "Name", "text": "abcd", "caret": 3, "anchor": 1 }, { "label": "Other", "text": "x", "caret": 1, "anchor": 1 }] });
        let r = dialog(&v, &MockFonts);
        let ids: Vec<&str> = r["hits"].as_array().unwrap().iter().map(|h| h["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["ok", "cancel", "field", "field"]);
        let draw = r["draw"].as_array().unwrap();
        assert!(draw.iter().any(|o| o[0] == "rect" && o[5] == "mix:surface:accent:0.45" && o[3].as_f64() == Some(14.0)), "the selection: 2 characters");
        assert!(draw.iter().any(|o| o[0] == "frame" && o[5] == "accent"), "the focused field outlined");
        assert!(texts(&r).contains(&"Give it a name.".to_owned()));
        let tx = r["hits"][2]["tx"].as_f64().unwrap();
        assert_eq!(caret_at(&json!({ "scale": 1, "text": "abcd", "tx": tx, "at": tx + 15.0 }), &MockFonts), 2);
        assert_eq!(caret_at(&json!({ "scale": 1, "text": "abcd", "tx": tx, "at": tx - 50.0 }), &MockFonts), 0);
        assert_eq!(caret_at(&json!({ "scale": 1, "text": "abcd", "tx": tx, "at": tx + 500.0 }), &MockFonts), 4);
    }
}
