//! Shapes, as the views answer them (overlays.rs, dialogs.rs, radial.rs, setup.rs, ribbon.rs, palette.rs),
//! recorded for the native view
//! (was Score Editor.lua's PV.paint and score/vector.lua's recording of it). A colour is one of the theme's
//! by its name, "sel" the score's selection colour, "mix:a:b:t" one t of the way from a to b ("divider": the
//! theme's dividers' amount), or [r, g, b].

use serde_json::Value;

use crate::glyphs as gl;
use crate::render::{Rec, DYN_FONT, MUSIC_FONT};

/// the theme's accent and its neutral, from the lightest (100) to the darkest (900)
const ACCENT: [u32; 9] = [0xf5f4ff, 0xe7e5fe, 0xd2cefd, 0xb5abfc, 0x968ae0, 0x796cbf, 0x5d5294, 0x423a6a, 0x2b2741];
const NEUTRAL: [u32; 9] = [0xf3f5fe, 0xe4e7f5, 0xcfd3e5, 0xb2b6ca, 0x9397ab, 0x75798c, 0x595d6c, 0x3f424d, 0x292b31];
/// dividers: the text's colour at this alpha over their ground
const DIVIDER: f64 = 0.16;

fn rgb(c: u32) -> [f64; 3] { [16, 8, 0].map(|s| (c >> s & 255) as f64 / 255.0) }
fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] { [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t) }
/// a colour of the theme by its name (none: not one of these)
pub fn colour(name: &str) -> Option<[f64; 3]> {
    let step = |ramp: &[u32; 9], n: &str| Some(rgb(ramp[n.strip_suffix("00")?.parse::<usize>().ok()?.checked_sub(1).filter(|&i| i < 9)?]));
    Some(match name {
        "bg" => rgb(0x161826),
        "surface" => rgb(0x232532),
        "text" => rgb(0xe9e9ed),
        "accent" => rgb(0x9184d9),
        "red" => rgb(0xec7a72),
        "red_900" => rgb(0x3b2128),
        "yellow" => rgb(0xe8c46a),
        "black" => [0.0; 3],
        "grey_30" => [0.3; 3],                                  // (a message where the score would be)
        "sel" => rgb(ACCENT[5]),
        "divider" => mix(colour("surface")?, colour("text")?, DIVIDER),
        "divider_bg" => mix(colour("bg")?, colour("text")?, DIVIDER),
        _ => {
            if let Some(m) = name.strip_prefix("mix:") {
                let mut p = m.split(':');
                let (a, b, t) = (colour(p.next()?)?, colour(p.next()?)?, p.next()?);
                return Some(mix(a, b, if t == "divider" { DIVIDER } else { t.parse().ok()? }))
            }
            match name.strip_prefix("neutral_") { Some(n) => step(&NEUTRAL, n)?, None => step(&ACCENT, name.strip_prefix("accent_")?)? }
        }
    })
}

/// a filled circle's outline (24 points), or its edge as lines. Pixels: about its centre pixel's centre;
/// filled, out to its edge pixels' far side
fn circle(rec: &mut Rec, x: f64, y: f64, r: f64, filled: bool) {
    let (x, y) = centre(rec, x, y);
    let r = if rec.px && filled { r + 0.5 } else { r };
    let at = |i: usize| { let a = i as f64 * std::f64::consts::PI / 12.0; (x + r * a.cos(), y + r * a.sin()) };
    if filled {
        let pts: Vec<f64> = (0..24).flat_map(|i| { let (a, b) = at(i); [a, b] }).collect();
        rec.poly(&pts);
    } else {
        for i in 0..24 { let ((a, b), (c, d)) = (at(i), at((i + 1) % 24)); rec.line(a, b, c, d) }
    }
}
/// a point's place: pixels, its pixel's centre
fn centre(rec: &Rec, x: f64, y: f64) -> (f64, f64) { if rec.px { (x + 0.5, y + 0.5) } else { (x, y) } }
/// a filled shape by its points
fn area(rec: &mut Rec, pts: &[f64]) {
    if rec.px { let p: Vec<f64> = pts.iter().map(|v| v + 0.5).collect(); rec.poly(&p) } else { rec.poly(pts) }
}
/// a box with rounded corners, filled or its outline
fn rounded(rec: &mut Rec, (x, y, w, h): (f64, f64, f64, f64), r: f64, filled: bool) {
    // (pixels: its edges on the pixel grid, else its pieces' antialiased edges meet at a fraction of a pixel, a seam
    // drawn lighter between them)
    let (x, y, w, h) = if rec.px { let (x, y) = (x.round(), y.round()); (x, y, (x + w).round() - x, (y + h).round() - y) } else { (x, y, w, h) };
    let r = r.min((w / 2.0).floor()).min((h / 2.0).floor());
    if filled {
        rec.rect(x + r, y, w - 2.0 * r, h);
        rec.rect(x, y + r, r, h - 2.0 * r);
        rec.rect(x + w - r, y + r, r, h - 2.0 * r);
        for (cx, cy) in [(x + r, y + r), (x + w - 1.0 - r, y + r), (x + r, y + h - 1.0 - r), (x + w - 1.0 - r, y + h - 1.0 - r)] { circle(rec, cx, cy, r, true) }
        return
    }
    let (w, h) = (w - 1.0, h - 1.0);                            // (through its edge pixels)
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let (x, y) = centre(rec, x, y);
    let mut pts = Vec::with_capacity(16);
    for (k, (cx, cy)) in [(x + w - r, y + h - r), (x + r, y + h - r), (x + r, y + r), (x + w - r, y + r)].into_iter().enumerate() {
        for i in 0..4 {
            let a = k as f64 * std::f64::consts::FRAC_PI_2 + i as f64 / 3.0 * std::f64::consts::FRAC_PI_2;
            pts.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    for i in 0..16 { let ((a, b), (c, d)) = (pts[i], pts[(i + 1) % 16]); rec.line(a, b, c, d) }
}
/// a line one pixel wide. Pixels: up or across, the pixels it covers
fn stroke(rec: &mut Rec, x1: f64, y1: f64, x2: f64, y2: f64) {
    if rec.px && y1 == y2 { rec.rect(x1.min(x2), y1, (x2 - x1).abs() + 1.0, 1.0) }
    else if rec.px && x1 == x2 { rec.rect(x1, y1.min(y2), 1.0, (y2 - y1).abs() + 1.0) }
    else { let ((a, b), (c, d)) = (centre(rec, x1, y1), centre(rec, x2, y2)); rec.line(a, b, c, d) }
}

/// shapes drawn, in their order: "rect" and "frame" (an outline) x, y, w, h, colour, alpha; "line" x1,
/// y1, x2, y2, colour, antialiased (always, here), alpha; "tri" its three points, colour, alpha; "area"
/// colour, alpha, its points in a list; "poly" colour, then its points; "circle" x, y, radius, colour, filled
/// (1, or left out; 0: its outline); "rrect" (rounded corners) x, y, w, h, their radius, colour, filled; "glyph"
/// x, y (its baseline), its name, pixels a staff space, colour, alpha; "text" x, y (its cell's top), the
/// text, size, colour, face (Arial), flags (gfx's: its letters' codes, b and i, a byte each); "dyn" (a dynamic)
/// x, y (its baseline), its name, pixels a staff space, colour. An alpha left out: 1
pub fn paint(rec: &mut Rec, shapes: &[Value]) -> Result<(), String> {
    for s in shapes {
        let bad = || format!("paint: not a shape: {s}");
        let n = |i: usize| s.get(i).and_then(Value::as_f64).ok_or_else(bad);
        let ink = |i: usize| -> Result<[f64; 3], String> {
            match s.get(i) {
                Some(Value::String(c)) => colour(c).ok_or_else(|| format!("paint: no colour {c:?}")),
                Some(c) => Ok([c.get(0), c.get(1), c.get(2)].map(|v| v.and_then(Value::as_f64).unwrap_or(0.0))),
                None => Err(bad()),
            }
        };
        let alpha = |i: usize| s.get(i).and_then(Value::as_f64).unwrap_or(1.0);
        match s.get(0).and_then(Value::as_str).unwrap_or("") {
            "rect" => {
                rec.set(ink(5)?, alpha(6));
                rec.rect(n(1)?, n(2)?, n(3)?, n(4)?);
            }
            "frame" => {
                rec.set(ink(5)?, alpha(6));
                let (x1, y1) = (n(1)?, n(2)?);
                let (x2, y2) = (x1 + n(3)?, y1 + n(4)?);
                if rec.px {                                      // (its edge pixels)
                    for (a, b, w, h) in [(x1, y1, x2 - x1, 1.0), (x1, y2 - 1.0, x2 - x1, 1.0), (x1, y1, 1.0, y2 - y1), (x2 - 1.0, y1, 1.0, y2 - y1)] { rec.rect(a, b, w, h) }
                } else {
                    for (a, b, c, d) in [(x1, y1, x2, y1), (x2, y1, x2, y2), (x1, y2, x2, y2), (x1, y1, x1, y2)] { rec.line(a, b, c, d) }
                }
            }
            "line" => {
                rec.set(ink(5)?, alpha(7));
                stroke(rec, n(1)?, n(2)?, n(3)?, n(4)?);
            }
            "tri" => {
                rec.set(ink(7)?, alpha(8));
                area(rec, &[n(1)?, n(2)?, n(3)?, n(4)?, n(5)?, n(6)?]);
            }
            "area" => {
                rec.set(ink(1)?, alpha(2));
                let pts: Vec<f64> = s.get(3).and_then(Value::as_array).ok_or_else(bad)?.iter().filter_map(Value::as_f64).collect();
                area(rec, &pts);
            }
            "poly" => {
                rec.set(ink(1)?, 1.0);
                let pts: Vec<f64> = s.as_array().ok_or_else(bad)?[2..].iter().filter_map(Value::as_f64).collect();
                area(rec, &pts);
            }
            "circle" => {
                rec.set(ink(4)?, 1.0);
                circle(rec, n(1)?, n(2)?, n(3)?, s.get(5).and_then(Value::as_f64).is_none_or(|v| v == 1.0));
            }
            "rrect" => {
                rec.set(ink(6)?, 1.0);
                rounded(rec, (n(1)?, n(2)?, n(3)?, n(4)?), n(5)?, s.get(7).and_then(Value::as_bool).unwrap_or(false));
            }
            "glyph" => {
                rec.set(ink(5)?, alpha(6));
                let name = s.get(3).and_then(Value::as_str).ok_or_else(bad)?;
                let c = char::from_u32(gl::glyph(name).cp).map_or(String::new(), String::from);
                rec.glyph(MUSIC_FONT, gl::EM * n(4)?, (n(1)? + 0.5).floor(), n(2)?, &c);
            }
            "text" => {
                rec.set(ink(5)?, 1.0);
                let face = s.get(6).and_then(Value::as_str).unwrap_or("Arial").replace(' ', "_");
                let flags = s.get(7).and_then(Value::as_u64).unwrap_or(0).to_le_bytes();
                rec.text(&face, n(4)?, flags.contains(&b'b'), flags.contains(&b'i'), n(1)?, n(2)?, s.get(3).and_then(Value::as_str).ok_or_else(bad)?);
            }
            "dyn" => {
                rec.set(ink(5)?, 1.0);
                rec.glyph(DYN_FONT, gl::DYN_EM * n(4)?, n(1)?, n(2)?, &gl::dyn_text(s.get(3).and_then(Value::as_str).ok_or_else(bad)?));
            }
            _ => return Err(bad()),
        }
    }
    Ok(())
}

/// shapes drawn at the window's pixels, kept to a box of it, as text
pub fn recorded(shapes: &[Value], x: f64, y: f64, w: f64, h: f64) -> Result<String, String> {
    let mut rec = Rec::pixels();
    rec.clip(x, y, w, h);
    paint(&mut rec, shapes)?;
    rec.unclip();
    Ok(rec.out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_themes_colours() {
        assert_eq!(colour("accent_100"), Some([245.0 / 255.0, 244.0 / 255.0, 1.0]));
        assert_eq!((colour("sel"), colour("accent_600")), (Some([121.0 / 255.0, 108.0 / 255.0, 191.0 / 255.0]), colour("sel")));
        assert_eq!(["accent_000", "accent_1000", "accent_", "accent_-100", "blue"].map(colour), [None; 5]);
        assert_eq!((colour("neutral_900"), colour("neutral_0")), (Some([41.0 / 255.0, 43.0 / 255.0, 49.0 / 255.0]), None));
        assert_eq!(colour("divider"), colour("mix:surface:text:divider"));
        assert_eq!((colour("mix:black:grey_30:0.5"), colour("mix:black:blue:0.5"), colour("mix:black:red")), (Some([0.15; 3]), None, None));
    }

    #[test]
    fn a_tables_shapes() {
        let of = |mut rec: Rec, shapes: Value| { paint(&mut rec, shapes.as_array().unwrap()).unwrap(); rec.out.lines().map(String::from).collect::<Vec<_>>() };
        let l = of(Rec::new(1.0), json!([["text", 3, 4, "a", 12.5, "text", "Times New Roman", 98 + 256 * 105], ["text", 3, 4, "", 12, "bg"], ["dyn", 1.25, 2, "p", 5, "text", true]]));
        assert_eq!(l[1], "T Times_New_Roman 12.500 1 1 3.000 4.000 61");
        assert!(l.len() == 3 && l[2].starts_with(&format!("E Leland_Text {:.3} 0 0 1.250 2.000 ", gl::DYN_EM * 5.0)), "no text, nothing: {l:?}");
        let l = of(Rec::new(1.0), json!([["rrect", 10, 20, 40, 30, 4, "bg", true]]));
        assert_eq!(l[1..4], ["R 14.000 20.000 32.000 30.000", "R 10.000 24.000 4.000 22.000", "R 46.000 24.000 4.000 22.000"]);
        assert!(l.len() == 8 && l[5].starts_with("G 24 49.000 24.000 "), "its corners: {l:?}");
        let l = of(Rec::new(1.0), json!([["rrect", 10, 20, 40, 30, 4, "bg", false], ["poly", "bg", 1, 2, 3, 4, 5, 6]]));
        assert_eq!((l.len(), l[1].as_str(), l[17].as_str()), (18, "L 49.000 45.000 48.464 47.000 1.000", "G 3 1.000 2.000 3.000 4.000 5.000 6.000"));
    }

    #[test]
    fn at_the_windows_pixels() {
        let mut rec = Rec::pixels();
        let shapes = json!([["line", 10, 20, 30, 20, "bg"], ["line", 10, 25, 10, 20, "bg"], ["line", 0, 0, 4, 4, "bg"], ["frame", 0, 0, 10, 6, "bg"], ["rect", 1, 2, 3, 4, "bg"],
                            ["tri", 0, 0, 4, 0, 0, 3, "bg"], ["circle", 10, 20, 4, "bg", 1, 1], ["circle", 10, 20, 4, "bg", 0]]);
        paint(&mut rec, shapes.as_array().unwrap()).unwrap();
        let l: Vec<&str> = rec.out.lines().collect();
        assert_eq!(l[1..10], ["R 10.000 20.000 21.000 1.000", "R 10.000 20.000 1.000 6.000", "L 0.500 0.500 4.500 4.500 1.000", "R 0.000 0.000 10.000 1.000",
                              "R 0.000 5.000 10.000 1.000", "R 0.000 0.000 1.000 6.000", "R 9.000 0.000 1.000 6.000", "R 1.000 2.000 3.000 4.000", "G 3 0.500 0.500 4.500 0.500 0.500 3.500"]);
        assert!(l[10].starts_with("G 24 15.000 20.500 ") && l[11].starts_with("L 14.500 20.500 "), "{l:?}");
        // (a card a fraction of a pixel wide: its pieces meet on the pixel grid, no seam between them)
        let mut rec = Rec::pixels();
        paint(&mut rec, &[json!(["rrect", 10, 20, 40.4, 30.6, 4, "bg", true])]).unwrap();
        let l: Vec<&str> = rec.out.lines().collect();
        assert_eq!(l[1..4], ["R 14.000 20.000 32.000 31.000", "R 10.000 24.000 4.000 23.000", "R 46.000 24.000 4.000 23.000"]);
    }

    #[test]
    fn shapes_recorded() {
        let mut rec = Rec::new(2.0);                       // (2 pixels a mm)
        rec.offset(-10.0, 0.0);
        let shapes = json!([["rect", 10, 20, 4, 6, [1, 0, 0.5], 0.25], ["frame", 10, 20, 4, 6, [1, 0, 0.5], 0.25], ["line", 12, 0, 14, 8, "accent", null, 0.5],
                            ["glyph", 19.6, 8, "noteheadBlack", 5, "accent"]]);
        paint(&mut rec, shapes.as_array().unwrap()).unwrap();
        let lines: Vec<&str> = rec.out.lines().collect();
        assert_eq!(lines[..6], ["C 1.000 0.000 0.500 0.250", "R 0.000 10.000 2.000 3.000", "L 0.000 10.000 2.000 10.000 0.500", "L 2.000 10.000 2.000 13.000 0.500",
                                "L 0.000 13.000 2.000 13.000 0.500", "L 0.000 10.000 0.000 13.000 0.500"]);
        assert_eq!(lines[6..], ["C 0.569 0.518 0.851 0.500", "L 1.000 0.000 2.000 4.000 0.500", "C 0.569 0.518 0.851 1.000", "E Leland 10.000 0 0 5.000 4.000 ee82a4"]);
        let mut rec = Rec::new(1.0);
        let shapes = json!([["tri", 0, 0, 4, 0, 0, 3, "sel", 0.5], ["area", "sel", 0.5, [1, 2, 3, 4, 5, 6, 7, 8]], ["circle", 10, 20, 4, [1, 1, 1], 1, 1], ["circle", 10, 20, 4, "sel", 0, 1]]);
        paint(&mut rec, shapes.as_array().unwrap()).unwrap();
        let lines: Vec<&str> = rec.out.lines().collect();
        assert_eq!(lines[1..3], ["G 3 0.000 0.000 4.000 0.000 0.000 3.000", "G 4 1.000 2.000 3.000 4.000 5.000 6.000 7.000 8.000"]);
        assert!(lines[4].starts_with("G 24 14.000 20.000 ") && lines[6].starts_with("L 14.000 20.000 ") && lines.len() == 6 + 24, "{lines:?}");
        assert!(paint(&mut rec, &[json!(["star", 1, 2])]).is_err() && paint(&mut rec, &[json!(["rect", 1, 2, 3, 4, "blue"])]).is_err());
    }
}
