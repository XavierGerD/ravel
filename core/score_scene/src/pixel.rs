//! Pixel placement and continuous stroke weights, independent of Direct2D.

/// A rect of a line's drawing aligned to pixels at `k` pixels per page unit (with the line placed on
/// a whole pixel): a thin horizontal one (a staff or ledger line) at an even weight of at least a
/// pixel, with continuous fractional thickness and a common centre phase. White paper keeps
/// snapped edges so headers meet their bars without seams. Other rects stay as they are.
pub fn snap_rect(x: f32, y: f32, w: f32, h: f32, k: f32, paper: bool) -> (f32, f32, f32, f32) {
    let (l, t, r, b) = (x * k, y * k, (x + w) * k, (y + h) * k);
    if h * k <= 12.0 && r - l > 4.0 * h * k {
        let th = (h * k).max(1.0);
        // One common phase for every staff/ledger line; only its coverage grows with zoom.
        let center = ((t + b) / 2.0 - 0.5).round() + 0.5;
        let top = center - th / 2.0;
        let left = l.round();
        let right = r.round().max(left + 1.0);
        return (left / k, top / k, (right - left) / k, th / k);
    }
    if w * k <= 12.0 && b - t > 4.0 * w * k {
        // Keep a stem's attachment edge and ends on pixels; let its coverage grow continuously.
        let tw = (w * k).max(1.0);
        let (left, top, bottom) = (l.round(), t.round(), b.round());
        return (left / k, top / k, tw / k, (bottom - top).max(1.0) / k);
    }
    if paper {
        let (l, t, r, b) = (l.round(), t.round(), r.round(), b.round());
        return (l / k, t / k, (r - l) / k, (b - t) / k);
    }
    (x, y, w, h)
}

/// A snapped rect (`r`) moved back inside its clip where snapping alone took it out: as recorded
/// (`rec`) it was inside the clip as recorded (`clip`), but a thin stroke moves by up to half a pixel
/// and widens to a whole one as it's snapped, while the clip's edges go to the nearest pixel (`drawn`:
/// snap_rect's, paper) — so a stroke flush with an edge, as a line's final barline is with the line's
/// right end, could land wholly past it and not be drawn at all. All x, y, w, h at `k` pixels per unit.
/// Only what's at most 12 pixels across on that axis moves (strokes); anything wider is cut as before.
pub fn keep_in_clip(r: (f32, f32, f32, f32), rec: (f32, f32, f32, f32), clip: (f32, f32, f32, f32), drawn: (f32, f32, f32, f32), k: f32) -> (f32, f32, f32, f32) {
    // one axis: v, len the snapped rect's; inside its clip as recorded (to the recording's precision,
    // 0.001), it ends inside the clip as drawn, flush with the edge it crossed
    let fit = |v: f32, len: f32, rv: f32, rlen: f32, c: f32, clen: f32, d: f32, dlen: f32| -> f32 {
        if len * k > 12.0 || len > dlen { return v }
        if rv + rlen <= c + clen + 1e-3 && (v + len - (d + dlen)) * k > 1e-3 { return d + dlen - len }
        if rv >= c - 1e-3 && (d - v) * k > 1e-3 { return d }
        v
    };
    (fit(r.0, r.2, rec.0, rec.2, clip.0, clip.2, drawn.0, drawn.2), fit(r.1, r.3, rec.1, rec.3, clip.1, clip.3, drawn.1, drawn.3), r.2, r.3)
}

/// A glyph's baseline y on the pixels of `k` (B55): one on the staff's grid of lines and spaces (a
/// notehead, a rest, an accidental...) where the staff lines are drawn (snap_rect) — on a line, at
/// that line's middle; in a space, halfway between the two lines — so it meets them exactly. lines:
/// the drawing's thin horizontal rects (staff and ledger lines), their middles and heights, by y;
/// space: the staff space (a music font's em is 4). Anything else (off the grid): where it was.
pub fn snap_glyph_y(y: f32, space: f32, lines: &[(f32, f32)], k: f32) -> f32 {
    if lines.is_empty() || space <= 0.0 { return y }
    let i = lines.partition_point(|l| l.0 < y);
    let mut best: Option<(f32, f32)> = None;
    for j in [i.wrapping_sub(1), i] {
        if let Some(&l) = lines.get(j) {
            if best.map_or(true, |b| (l.0 - y).abs() < (b.0 - y).abs()) { best = Some(l) }
        }
    }
    let Some((y0, _)) = best else { return y };
    if (y - y0).abs() > space * 8.0 { return y }
    let t = (y - y0) / (space / 2.0);
    let n = t.round();
    if (t - n).abs() > 0.02 { return y }
    let f = |v: f32| ((v * k - 0.5).round() + 0.5) / k;   // (a line at v: its middle, as snap_rect draws it)
    let at = y0 + n * space / 2.0;
    if (n as i64) % 2 == 0 { f(at) } else { (f(at - space / 2.0) + f(at + space / 2.0)) / 2.0 }
}

#[cfg(test)]
mod tests {
    use super::snap_rect;

    // device pixels of a snapped rect at k pixels per unit, the line placed on a whole pixel
    fn px(r: (f32, f32, f32, f32), k: f32) -> (f32, f32, f32, f32) {
        ((r.0 * k).round(), (r.1 * k).round(), (r.2 * k).round(), (r.3 * k).round())
    }

    #[test]
    fn stroke_weight_changes_continuously_with_zoom() {
        for vertical in [false, true] {
            let mut previous: Option<f32> = None;
            for n in 0..=200 {
                let k = 10.0 + n as f32 * 0.01;
                let r = if vertical { snap_rect(2.3, 3.7, 0.135, 8.0, k, false) }
                    else { snap_rect(2.3, 3.7, 80.0, 0.135, k, false) };
                let weight = if vertical { r.2 * k } else { r.3 * k };
                if let Some(p) = previous { assert!((weight - p).abs() < 0.002); }
                assert!((weight - 0.135 * k).abs() < 1e-5);
                previous = Some(weight);
            }
        }
    }

    #[test]
    fn staff_lines_have_equal_fractional_weights() {
        // a 0.176 mm staff line: one weight at each zoom (at least a pixel), whole pixels, near where it was
        for &k in &[3.1f32, 5.67, 7.0, 9.3, 12.75, 17.3, 23.9] {
            let lines: Vec<_> = (0..5).map(|i| snap_rect(13.494, 12.7 + i as f32 * 1.764, 900.0, 0.176, k, false)).collect();
            let weights: Vec<f32> = lines.iter().map(|r| (r.3 * k * 1000.0).round() / 1000.0).collect();
            assert!(weights.iter().all(|w| *w == weights[0] && *w >= 1.0), "{k}: {weights:?}");
            for (i, r) in lines.iter().enumerate() {
                let y = (12.7 + i as f32 * 1.764 + 0.088) * k;
                assert!(((r.1 + r.3 / 2.0) * k - y).abs() <= 1.0, "{k}: line {i} moved");
                let phase = (r.1 + r.3 / 2.0) * k - 0.5;
                assert!((phase - phase.round()).abs() < 1e-3, "{k}: inconsistent phase");
            }
        }
    }

    #[test]
    fn one_weight_where_it_is_half_a_pixel() {
        // a 0.088 mm staff line (3.5 mm staves) at about 1.5 pixels: every line of the page the same
        // weight, wherever it is (its edges' difference rounded, lines flipped between 1 and 2)
        for &k in &[17.0454f32, 17.0455, 17.0456, 11.3636, 28.409] {
            let weights: Vec<f32> = (0..40)
                .map(|i| { let r = snap_rect(-160.073, 8.114 + i as f32 * 0.882 + (i / 5) as f32 * 0.8, 346.075, 0.088, k, false); (r.3 * k).round() })
                .collect();
            assert!(weights.iter().all(|w| *w == weights[0]), "{k}: {weights:?}");
        }
    }

    #[test]
    fn header_meets_bars() {
        // the paper before a line's bars and the header's staff line over it end on the same pixel
        for &k in &[5.67f32, 9.3, 12.75, 17.3, 23.9] {
            let paper = px(snap_rect(0.0, 0.0, 31.309, 26.811, k, true), k);
            let header = px(snap_rect(13.494, 12.7, 17.815, 0.176, k, false), k);
            assert_eq!(paper.0 + paper.2, header.0 + header.2, "{k}");
        }
    }

    #[test]
    fn others_as_they_are() {
        assert_eq!(snap_rect(35.983, 11.906, 2.0, 5.909, 9.3, false), (35.983, 11.906, 2.0, 5.909));   // (a wide one)
    }

    #[test]
    fn stems_on_pixels() {
        // a stem (B55): its left edge, ends and an even width on whole pixels, the same width wherever it is
        for k in [9.3f32, 19.27, 24.0, 31.7] {
            let widths: Vec<f32> = (0..20).map(|i| {
                let r = snap_rect(35.983 + i as f32 * 0.137, 11.906, 0.135, 5.909, k, false);
                for v in [r.0, r.1, r.1 + r.3] { assert!((v * k - (v * k).round()).abs() < 1e-3, "{k}: not on a pixel") }
                (r.2 * k).round()
            }).collect();
            assert!(widths.iter().all(|&w| w == widths[0] && w >= 1.0), "{k}: {widths:?}");
        }
    }

    #[test]
    fn final_barline_inside_the_line() {
        // a justified line's final barline (4.5 mm staves: 0.18 mm, ending at 186 mm) flush with the
        // line's clip (186.002 mm, as recorded): drawn inside the clip as drawn at every zoom, at its
        // full weight, ending where the clip does (where the staff lines end); snapped alone, it was
        // put wholly past the clip at about a third of the zooms under 5.6 pixels a mm
        use super::keep_in_clip;
        let clip = (0.0f32, 0.0, 186.002, 20.108);
        let bar = (185.82f32, 10.463, 0.18, 4.5);
        let mut snapped_out = 0;
        for i in 0..2700 {
            let k = 1.3 + i as f32 * 0.01;
            let d = snap_rect(clip.0, clip.1, clip.2, clip.3, k, true);
            let s = snap_rect(bar.0, bar.1, bar.2, bar.3, k, false);
            if s.0 * k >= (d.0 + d.2) * k - 1e-3 { snapped_out += 1 }
            let r = keep_in_clip(s, bar, clip, d, k);
            let (l, rr, cr) = (r.0 * k, (r.0 + r.2) * k, (d.0 + d.2) * k);
            assert!(rr <= cr + 1e-3, "{k}: past the clip ({l}..{rr}, clip {cr})");
            assert!((rr - cr).abs() < 1e-3 || rr - l >= (bar.2 * k).max(1.0) - 1e-3, "{k}: cut ({l}..{rr}, clip {cr})");
            assert!((r.2 - s.2).abs() < 1e-6 && (r.1 - s.1).abs() < 1e-6, "{k}: its weight or height changed");
        }
        assert!(snapped_out > 100, "the case isn't exercised ({snapped_out})");
        // a stem well inside: as snap_rect put it
        for k in [4.4f32, 9.3, 24.0] {
            let d = snap_rect(clip.0, clip.1, clip.2, clip.3, k, true);
            let s = snap_rect(120.3, 11.0, 0.135, 3.5, k, false);
            assert_eq!(keep_in_clip(s, (120.3, 11.0, 0.135, 3.5), clip, d, k), s);
        }
    }

    #[test]
    fn noteheads_on_the_lines() {
        // a glyph on the staff's grid (B55): on a line, at its middle as snap_rect draws it; in a space,
        // halfway between the two; off the grid, where it was
        use super::snap_glyph_y;
        for k in [9.3f32, 19.27, 24.0, 31.7] {
            let (top, space, h) = (12.7f32, 1.125f32, 0.124f32);
            let lines: Vec<(f32, f32)> = (0..5).map(|i| (top + i as f32 * space, h)).collect();
            let mid = |i: usize| { let r = snap_rect(0.0, lines[i].0 - h / 2.0, 100.0, h, k, false); r.1 + r.3 / 2.0 };
            for i in 0..5 {
                assert!((snap_glyph_y(lines[i].0, space, &lines, k) - mid(i)).abs() < 1e-4, "{k}: line {i}");
                if i < 4 {
                    let y = snap_glyph_y(lines[i].0 + space / 2.0, space, &lines, k);
                    assert!((y - (mid(i) + mid(i + 1)) / 2.0).abs() < 1e-4, "{k}: space {i}");
                }
            }
            assert_eq!(snap_glyph_y(top + 0.3, space, &lines, k), top + 0.3);
        }
    }
}
