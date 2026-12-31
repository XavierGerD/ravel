//! What the editor shows over the score (Score Editor.lua): cards in the middle of
//! the score's room (a question with its yes and Cancel, recording rubato's, a
//! popup with its title) and a dialog in the view, there too (PV.input: its title,
//! a row to each field, the problem its OK answered, OK and Cancel in the middle under them). Here their layout and drawing as shapes (colours
//! by name: paint.rs's; "mix:a:b:t" a colour between two of the theme's, t of the way, "divider" the
//! theme's divider amount), what can be clicked, and the character a press in a field puts the caret
//! before. Typing into a field is field.rs's. And the notices over the score (PV.notices): the note
//! input's hint at the mouse, recording rubato's banners (a card in the middle, with its own buttons), the
//! zoom; and the toasts at the top of the score's room, what needs no answer (messages.rs). (banner(): a
//! banner under the toolbar, the tests' still.)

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

/// a card (a popup, a notice, a message...) laid out for a room so wide: its title (empty: no title row), its
/// text in lines, its buttons and their widths (bw: theirs together), a progress bar (how far, 0 to 1), how
/// wide inside its padding and its size, its colours; inline: one line with its buttons beside it
struct Card {
    title: String, th: f64, lines: Vec<String>, lh: f64,
    list: Vec<(String, String)>, widths: Vec<f64>, bw: f64,
    progress: Option<f64>, inline: bool, pad: f64, inner: f64, w: f64, h: f64,
    bg: String, fg: String, edge: String,
}

impl Pen<'_> {
    /// a card's spec (title, text, buttons = { { id, label } }, progress, bg, fg, edge: colours' names; the
    /// accent's dark ground, its light text, a lighter outline when none) laid out for a room `room` wide: no
    /// wider than 420 points nor than the room less a margin each side; a short line with no title its buttons
    /// beside it, else its title, its text wrapped under it, its buttons at its foot
    fn card(&self, v: &Value, room: f64) -> Card {
        let colour = |k: &str, d: &str| v.get(k).and_then(Value::as_str).unwrap_or(d).to_owned();
        let list: Vec<(String, String)> = v.get("buttons").and_then(Value::as_array).map_or(vec![], |a| a.iter().map(|b| {
            (b.get(0).and_then(Value::as_str).unwrap_or("").to_owned(), b.get(1).and_then(Value::as_str).unwrap_or("").to_owned())
        }).collect());
        let (widths, bw) = buttons(self, &list);
        let bw = (bw - self.p(6.0)).max(0.0);                          // (no room after the last)
        let (size, tsize, bh) = (self.p(14.0), self.p(16.0), self.p(26.0));
        let title = text(v, "title").to_owned();
        let (tw, th) = if title.is_empty() { (0.0, 0.0) } else { self.fonts.measure("Arial", tsize, true, false, &title) };
        let progress = v.get("progress").and_then(Value::as_f64).map(|f| f.clamp(0.0, 1.0));
        let said = text(v, "text");
        let lh = self.measure("Ag", size).1;
        let pad = self.p(18.0);
        let most = self.p(420.0).min(room - 2.0 * self.p(24.0) - 2.0 * pad).max(self.p(160.0));
        let (bg, fg, edge) = (colour("bg", "accent_900"), colour("fg", "accent_100"), colour("edge", "accent_700"));
        let one = self.measure(said, size).0;
        let beside = if list.is_empty() { 0.0 } else { self.p(16.0) + bw };
        if title.is_empty() && progress.is_none() && !said.contains('\n') && one + beside <= most {
            let pad = self.p(12.0);
            let inner = one + beside;
            return Card { title, th, lines: vec![said.to_owned()], lh, list, widths, bw, progress, inline: true, pad, inner,
                          w: inner + 2.0 * pad, h: 2.0 * pad + lh.max(if bw > 0.0 { bh } else { 0.0 }), bg, fg, edge };
        }
        let (lines, widest) = self.wrap(said, most, size);
        let bar = if progress.is_some() { self.p(8.0) + self.p(14.0) } else { 0.0 };
        let inner = widest.max(tw).max(bw).max(self.p(if progress.is_some() { 360.0 } else { 240.0 }));
        let head = if title.is_empty() { 0.0 } else { th + self.p(10.0) };
        let foot = if list.is_empty() { 0.0 } else { self.p(18.0) + bh };
        let h = pad + head + lines.len() as f64 * lh + bar + foot + pad;
        Card { title, th, lines, lh, list, widths, bw, progress, inline: false, pad, inner, w: inner + 2.0 * pad, h, bg, fg, edge }
    }

    /// a card drawn with its corner at (x, y), the mouse at m: its buttons as hits ({ id, x, y, w, h })
    fn draw_card(&mut self, c: &Card, x: f64, y: f64, (mx, my): (f64, f64)) -> Vec<Value> {
        let (r, size, bh) = (self.p(8.0), self.p(14.0), self.p(26.0));
        self.rrect(x, y, c.w, c.h, r, &c.bg, true);
        self.rrect(x, y, c.w, c.h, r, &c.edge, false);
        let (mut bx, by) = if c.inline {
            self.text(x + c.pad, y + ((c.h - c.lh) / 2.0).floor(), &c.lines[0], size, &c.fg);
            (x + c.w - c.pad - c.bw, y + ((c.h - bh) / 2.0).floor())
        } else {
            let mut ty = y + c.pad;
            if !c.title.is_empty() {
                self.out.push(json!(["text", x + c.pad, ty, c.title, self.p(16.0), "text", "Arial", b'b']));
                ty += c.th + self.p(10.0);
            }
            for (i, line) in c.lines.iter().enumerate() { self.text(x + c.pad, ty + i as f64 * c.lh, line, size, &c.fg) }
            if let Some(f) = c.progress {
                let (by, bh) = (ty + c.lines.len() as f64 * c.lh + self.p(14.0), self.p(8.0));
                self.rrect(x + c.pad, by, c.inner, bh, bh / 2.0, "accent_700", true);
                if f > 0.0 { self.rrect(x + c.pad, by, (c.inner * f).max(bh), bh, bh / 2.0, "accent_300", true) }
            }
            (x + c.w - c.pad - c.bw, y + c.h - c.pad - bh)
        };
        let mut hits = Vec::new();
        for (b, &bw) in c.list.iter().zip(&c.widths) {
            self.button(&b.1, bx, by, bw, bh, mx >= bx && mx < bx + bw && my >= by && my < by + bh, &c.bg);
            hits.push(json!({ "id": b.0, "x": bx, "y": by, "w": bw, "h": bh }));
            bx += bw + self.p(6.0);
        }
        hits
    }
}

/// cards one over another in the middle of the room (JSON: scale, x, y: the room's corner, w, h: its far edges,
/// mouse), 12 points apart, each by its spec (Pen::card's): each one's { draw, buttons = { { id, x, y, w, h } } }
pub fn column(v: &Value, cards: &[Value], fonts: &dyn Fonts) -> Vec<Value> {
    let mut pen = Pen { out: Vec::new(), fonts, scale: num(v, "scale", 1.0).max(0.01) };
    let (x0, y0, x1, y1) = (num(v, "x", 0.0), num(v, "y", 0.0), num(v, "w", 800.0), num(v, "h", 600.0));
    let m = mouse(v);
    let laid: Vec<Card> = cards.iter().map(|c| pen.card(c, x1 - x0)).collect();
    let gap = pen.p(12.0);
    let total = laid.iter().map(|c| c.h).sum::<f64>() + gap * laid.len().saturating_sub(1) as f64;
    let mut y = (y0 + (y1 - y0 - total) / 2.0).max(y0 + pen.p(8.0)).floor();
    let mut out = Vec::new();
    for c in &laid {
        let x = (x0 + (x1 - x0 - c.w) / 2.0).max(x0).floor();
        let hits = pen.draw_card(c, x, y, m);
        out.push(json!({ "draw": std::mem::take(&mut pen.out), "buttons": hits }));
        y = (y + c.h + gap).floor();
    }
    out
}

/// a popup in the middle of the room (JSON: scale, x, y: the room's corner, w, h: its far edges, mouse, title,
/// text, buttons = { { id, label } }, progress): its title, its text wrapped under it, its buttons at its foot, on
/// the right (a card: Pen::card's). { draw, buttons = { { id, x, y, w, h } } }
pub fn popup(v: &Value, fonts: &dyn Fonts) -> Value { column(v, std::slice::from_ref(v), fonts).remove(0) }

/// a dialog in the middle of the room (JSON: scale, x, y: the room's corner, w, h: its far edges (no h: at
/// its top), mouse, title, fields = { { label, text, caret, anchor, extra } } (caret, anchor: characters),
/// focus, error): its title with OK and Cancel beside it, a row to each field (its label, its box: the
/// focused one's selection and caret), the problem under them. { draw, hits = { { id = "ok" / "cancel" /
/// "field", k, x, y, w, h, tx } } } (tx: where a field's text starts)
pub fn dialog(v: &Value, fonts: &dyn Fonts) -> Value {
    let mut pen = Pen { out: Vec::new(), fonts, scale: num(v, "scale", 1.0).max(0.01) };
    let (left, top, ww) = (num(v, "x", 0.0), num(v, "y", 0.0), num(v, "w", 800.0));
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
    let stops = |f: &Value| -> Option<Vec<String>> { f.get("stops")?.as_array().map(|a| a.iter().map(|s| s.as_str().unwrap_or("").to_owned()).collect()) };
    let widest = |pen: &Pen, s: &[String]| s.iter().map(|t| pen.measure(t, size).0).fold(0f64, f64::max);
    for f in &fields {
        lw = lw.max(pen.measure(text(f, "label"), size).0);
        fw = fw.max(pen.p(220.0 + num(f, "extra", 0.0))).max(pen.measure(text(f, "text"), size).0 + pen.p(16.0));
        if let Some(s) = stops(f) { fw = fw.max(pen.p(160.0) + gap + widest(&pen, &s)) }
    }
    fw = fw.min(pen.p(120.0).max(ww - left - 2.0 * pad - lw - gap));
    let title = text(v, "title");
    let inner = (lw + gap + fw).max(pen.measure(title, size).0).max(bw);
    let problem = match v.get("error").and_then(Value::as_str) { Some(e) => pen.wrap(e, inner, size).0, None => vec![] };
    let w = inner + 2.0 * pad;
    // (its title, a row to each field, the problem, the buttons)
    let h = row + fields.len() as f64 * row + problem.len() as f64 * th + pen.p(6.0) + row + pen.p(4.0);
    let x0 = (left + (ww - left - w) / 2.0).max(left).floor();
    let y0 = (top + (num(v, "h", top + h) - top - h) / 2.0).max(top).floor();
    pen.rect(x0, y0, w, h, bg);
    pen.frame(x0, y0, w, h, "accent_700");
    pen.text(x0 + pad, y0 + (row - th) / 2.0, title, size, fg);
    let mut hits = Vec::new();
    for (i, f) in fields.iter().enumerate() {
        let k = i + 1;
        let y = y0 + row * k as f64;
        pen.text(x0 + pad, y + (row - th) / 2.0, text(f, "label"), size, fg);
        let (fx, fy, fh) = (x0 + pad + lw + gap, y + pen.p(2.0), row - pen.p(4.0));
        if let Some(s) = stops(f).filter(|s| !s.is_empty()) {
            // (a slider: its track, the part up to its knob filled, a tick at each stop; the stop's name after it)
            let at = text(f, "text").trim().parse::<usize>().unwrap_or(0).min(s.len() - 1);
            let r = pen.p(7.0);
            let (tx, tw, mid) = (fx + r, fw - widest(&pen, &s) - gap - 2.0 * r, y + row / 2.0);
            let kx = tx + if s.len() > 1 { tw * at as f64 / (s.len() - 1) as f64 } else { 0.0 };
            let bh = pen.p(4.0);
            pen.rrect(tx, mid - bh / 2.0, tw, bh, bh / 2.0, "mix:accent_900:text:divider", true);
            pen.rrect(tx, mid - bh / 2.0, kx - tx, bh, bh / 2.0, "accent", true);
            for j in 0..s.len() {
                let sx = tx + if s.len() > 1 { tw * j as f64 / (s.len() - 1) as f64 } else { 0.0 };
                pen.rect((sx - pen.p(0.5)).floor(), mid + r + pen.p(1.0), 1f64.max(pen.p(1.0)), pen.p(3.0), "mix:accent_900:text:divider");
            }
            if k == focus { pen.rrect(kx - r - pen.p(2.0), mid - r - pen.p(2.0), 2.0 * r + pen.p(4.0), 2.0 * r + pen.p(4.0), r + pen.p(2.0), "accent", false) }
            pen.rrect(kx - r, mid - r, 2.0 * r, 2.0 * r, r, "accent_100", true);
            let wx = fx + fw - widest(&pen, &s);
            pen.text(wx, y + (row - th) / 2.0, &s[at], size, fg);
            hits.push(json!({ "id": "slider", "k": k, "x": tx - r, "y": fy, "w": tw + 2.0 * r, "h": fh, "tx": tx }));
            continue
        }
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
    // (OK and Cancel at the bottom, in the middle)
    let mut bx = (x0 + (w - (bw - pen.p(6.0))) / 2.0).floor();
    let by = y0 + row * (fields.len() + 1) as f64 + problem.len() as f64 * th + pen.p(6.0) + pen.p(3.0);
    for (b, bw1) in list.iter().zip(widths) {
        let bh = row - pen.p(6.0);
        pen.button(&b.1, bx, by, bw1, bh, mx >= bx && mx < bx + bw1 && my >= by && my < by + bh, bg);
        hits.push(json!({ "id": b.0, "x": bx, "y": by, "w": bw1, "h": bh }));
        bx += bw1 + pen.p(6.0);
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

/// what the notice that a newer version was installed says
pub const UPDATED: &str = "The Score Editor was updated: close it and open it again to use the new version.";

/// the room the cards take the middle of (notices()'s JSON, Pen::card's): past the gutter when the score
/// shows, under the toolbar, short of the scrollbars
pub fn room(v: &Value) -> Value {
    let left = if v.get("gutter").and_then(Value::as_bool).unwrap_or(false) { num(v, "x", 0.0) } else { 0.0 };
    json!({ "scale": num(v, "scale", 1.0), "x": left, "y": num(v, "y", 0.0), "w": num(v, "w", 800.0) - num(v, "right", 0.0),
            "h": num(v, "h", 600.0) - num(v, "bottom", 0.0), "mouse": v.get("mouse").cloned().unwrap_or(Value::Null) })
}

/// the toasts at the top of the room (room()'s JSON), one under another, 8 points apart, each a card with no
/// buttons (Pen::card's), its outline lighter under the mouse: each clicked anywhere (its hit: toast_<id>).
/// { draw, buttons = { { id, x, y, w, h } } }
pub fn toasts(room: &Value, list: &[(u64, &str)], fonts: &dyn Fonts) -> Value {
    let mut pen = Pen { out: Vec::new(), fonts, scale: num(room, "scale", 1.0).max(0.01) };
    let (x0, x1) = (num(room, "x", 0.0), num(room, "w", 800.0));
    let (mx, my) = mouse(room);
    let mut y = (num(room, "y", 0.0) + pen.p(10.0)).floor();
    let mut hits = Vec::new();
    for &(id, text) in list {
        let mut c = pen.card(&json!({ "text": text }), x1 - x0);
        let x = (x0 + (x1 - x0 - c.w) / 2.0).max(x0).floor();
        if mx >= x && mx < x + c.w && my >= y && my < y + c.h { c.edge = "accent_400".into() }
        pen.draw_card(&c, x, y, (mx, my));
        hits.push(json!({ "id": format!("toast_{id}"), "x": x, "y": y, "w": c.w, "h": c.h }));
        y = (y + c.h + pen.p(8.0)).floor();
    }
    json!({ "draw": pen.out, "buttons": hits })
}

/// the notices over the score (JSON: scale, x, y: the score's corner (the gutter's width, the
/// toolbar's height), w, h: the window's size, mouse; hint: the note input's (its name at the
/// mouse); banner: { text, bg, fg, edge, buttons } (recording rubato's); said: the question shown (a card's
/// spec, drawn by the caller over what's open over these, its place kept among them); gutter: the score
/// shown (the room past the gutter), zoom: the staff space's zoom, right and bottom: the scrollbars' room by
/// it). The banner and the said one are cards one over another in the middle of the room (column()'s), each
/// with its buttons. { draw, buttons, said: its { draw, buttons } }
pub fn notices(v: &Value, fonts: &dyn Fonts) -> Value {
    let mut pen = Pen { out: Vec::new(), fonts, scale: num(v, "scale", 1.0).max(0.01) };
    let (x0, y0, ww, wh) = (num(v, "x", 0.0), num(v, "y", 0.0), num(v, "w", 800.0), num(v, "h", 600.0));
    let (mx, my) = mouse(v);
    if let Some(hint) = v.get("hint").and_then(Value::as_str) {
        let size = pen.p(13.0);
        let (x, y) = (mx + pen.p(14.0), my - pen.p(18.0));
        pen.text(x, y, hint, size, "accent_700");
    }
    let mut cards = Vec::new();
    if let Some(b) = v.get("banner").filter(|b| b.is_object()) { cards.push(b.clone()) }
    let said = v.get("said").filter(|s| s.is_object()).map(|s| { cards.push(s.clone()); cards.len() - 1 });
    let (mut hits, mut said_r) = (Vec::new(), Value::Null);
    for (i, mut r) in column(&room(v), &cards, fonts).into_iter().enumerate() {
        if Some(i) == said { said_r = r; continue }
        if let Value::Array(d) = r["draw"].take() { pen.out.extend(d) }
        if let Value::Array(b) = r["buttons"].take() { hits.extend(b) }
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
    json!({ "draw": pen.out, "buttons": hits, "said": said_r })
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

    /// the cards drawn (their grounds: a card's corners round by 8, a button's by 4): x, y, w, h
    fn cards(r: &Value) -> Vec<[f64; 4]> {
        r["draw"].as_array().unwrap().iter().filter(|o| o[0] == "rrect" && o[7] == true && o[5] == 8.0).map(|o| [1, 2, 3, 4].map(|i| o[i].as_f64().unwrap())).collect()
    }
    fn button<'a>(r: &'a Value, id: &str) -> &'a Value { r["buttons"].as_array().unwrap().iter().find(|b| b["id"] == id).unwrap() }

    #[test]
    fn the_notices() {
        let v = json!({ "scale": 1, "x": 120, "y": 30, "w": 800, "h": 600, "mouse": { "x": 400, "y": 300 }, "hint": "C4",
                        "gutter": true, "zoom": 9 });
        let r = notices(&v, &MockFonts);
        let t = texts(&r);
        assert_eq!(t, ["C4", "Zoom: 9.00"]);
        assert!(r["buttons"].as_array().unwrap().is_empty());
        let d = r["draw"].as_array().unwrap();
        let at = |s: &str| d.iter().find(|o| o[0] == "text" && o[3] == s).map(|o| (o[1].as_f64().unwrap(), o[2].as_f64().unwrap())).unwrap();
        assert_eq!(at("C4"), (414.0, 282.0), "the hint at the mouse");
        // the zoom: "Zoom: 9.00" at 13 px is 65 x 13 (MockFonts), 81 x 23 with its padding, in the corner
        assert_eq!(at("Zoom: 9.00"), (800.0 - 81.0 - 10.0 + 8.0, 600.0 - 23.0 - 10.0 + 5.0));
        assert!(d.iter().any(|o| o[0] == "rect" && o[5] == "surface" && o[6].as_f64() == Some(0.94)));
        // the one said: in the middle of the room past the gutter, drawn by the caller
        let mut with = v.clone();
        with["said"] = json!({ "text": "Replace it?", "buttons": [["said_yes", "Replace (Enter)"], ["said_no", "Cancel (Esc)"]] });
        let w = notices(&with, &MockFonts);
        assert_eq!((texts(&w), texts(&w["said"])), (t, vec!["Replace it?".into(), "Replace (Enter)".into(), "Cancel (Esc)".into()]));
        let c = cards(&w["said"]);
        assert!((c[0][0] + c[0][2] / 2.0 - 460.0).abs() <= 1.0 && ((c[0][1] + c[0][3] / 2.0) - 315.0).abs() <= 1.0, "{c:?}");
        // recording rubato's, with its own buttons, its own colours
        let r = notices(&json!({ "scale": 1, "x": 120, "y": 30, "w": 800, "h": 600,
                                 "banner": { "text": "Recording.", "bg": "red_900", "fg": "red", "edge": "mix:red_900:red:0.5", "buttons": [["rb_done", "Done"]] } }), &MockFonts);
        assert_eq!(texts(&r), ["Recording.", "Done"]);
        assert_eq!(r["buttons"][0]["id"], "rb_done");
        assert!(r["draw"].as_array().unwrap().iter().any(|o| o[0] == "rrect" && o[6] == "mix:red_900:red:0.5" && o[7] == false));
    }

    #[test]
    fn the_toasts_at_the_top() {
        let v = json!({ "scale": 1, "x": 120, "y": 30, "w": 800, "h": 600, "gutter": true, "mouse": { "x": 460, "y": 50 } });
        let r = toasts(&room(&v), &[(4, "Copied."), (9, "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty")], &MockFonts);
        let t = texts(&r);
        assert_eq!(t[0], "Copied.", "no OK: {t:?}");
        assert!(t.len() > 2, "a long one wrapped: {t:?}");
        let c = cards(&r);
        let hits = r["buttons"].as_array().unwrap();
        assert_eq!(hits.iter().map(|b| b["id"].as_str().unwrap()).collect::<Vec<_>>(), ["toast_4", "toast_9"]);
        for (b, c) in hits.iter().zip(&c) {
            assert_eq!([b["x"].as_f64().unwrap(), b["y"].as_f64().unwrap(), b["w"].as_f64().unwrap(), b["h"].as_f64().unwrap()], *c, "clicked anywhere on it");
            assert!((c[0] + c[2] / 2.0 - 460.0).abs() <= 1.0, "centred across the room past the gutter: {c:?}");
        }
        assert!(c[0][1] == 40.0 && c[1][1] == (c[0][1] + c[0][3] + 8.0).floor(), "at the top, under the toolbar, one under another: {c:?}");
        let edges: Vec<&Value> = r["draw"].as_array().unwrap().iter().filter(|o| o[0] == "rrect" && o[7] == false).map(|o| &o[6]).collect();
        assert_eq!(edges, [&json!("accent_400"), &json!("accent_700")], "the one under the mouse outlined lighter");
    }

    #[test]
    fn a_dialog_its_fields_and_caret() {
        let v = json!({ "scale": 1, "x": 0, "y": 30, "w": 900, "title": "Name", "focus": 1, "error": "Give it a name.",
                        "fields": [{ "label": "Name", "text": "abcd", "caret": 3, "anchor": 1 }, { "label": "Other", "text": "x", "caret": 1, "anchor": 1 }] });
        let r = dialog(&v, &MockFonts);
        let ids: Vec<&str> = r["hits"].as_array().unwrap().iter().map(|h| h["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["field", "field", "ok", "cancel"]);
        let hit = |k: usize| [0, 1, 2, 3].map(|i| r["hits"][k][["x", "y", "w", "h"][i]].as_f64().unwrap());
        let (ok, cancel, other, frame) = (hit(2), hit(3), hit(1), [1, 2, 3, 4].map(|i| r["draw"][0][i].as_f64().unwrap()));
        assert!(ok[1] > other[1] + other[3] && ok[1] == cancel[1], "the buttons under the fields, side by side: {ok:?} {cancel:?}");
        assert!(((ok[0] + cancel[0] + cancel[2]) / 2.0 - (frame[0] + frame[2] / 2.0)).abs() <= 1.0, "...in the middle: {ok:?} {cancel:?} {frame:?}");
        assert!(ok[1] + ok[3] < frame[1] + frame[3], "...inside it");
        let draw = r["draw"].as_array().unwrap();
        assert!(draw.iter().any(|o| o[0] == "rect" && o[5] == "mix:surface:accent:0.45" && o[3].as_f64() == Some(14.0)), "the selection: 2 characters");
        assert!(draw.iter().any(|o| o[0] == "frame" && o[5] == "accent"), "the focused field outlined");
        assert!(texts(&r).contains(&"Give it a name.".to_owned()));
        // in the middle of its room (none down: at its top)
        let b = |r: &Value| [1, 2, 3, 4].map(|i| r["draw"][0][i].as_f64().unwrap());
        let at_top = b(&r);
        assert!(r["draw"][0][0] == "rect" && (at_top[0] + at_top[2] / 2.0 - 450.0).abs() <= 1.0 && at_top[1] == 30.0, "{at_top:?}");
        let mut room = v.clone();
        room["h"] = json!(600);
        let mid = b(&dialog(&room, &MockFonts));
        assert!(mid[0] == at_top[0] && (mid[1] + mid[3] / 2.0 - 315.0).abs() <= 1.0, "{mid:?}");
        let tx = r["hits"][0]["tx"].as_f64().unwrap();
        assert_eq!(caret_at(&json!({ "scale": 1, "text": "abcd", "tx": tx, "at": tx + 15.0 }), &MockFonts), 2);
        assert_eq!(caret_at(&json!({ "scale": 1, "text": "abcd", "tx": tx, "at": tx - 50.0 }), &MockFonts), 0);
        assert_eq!(caret_at(&json!({ "scale": 1, "text": "abcd", "tx": tx, "at": tx + 500.0 }), &MockFonts), 4);
    }
}
