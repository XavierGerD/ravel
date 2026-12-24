//! The page view's geometry, as the core has it (score_core's editor.rs, its Window and zoom; scroll.rs;
//! mouse.rs's wheel): pages side by side `gap` pixels apart,
//! centred while they fit, `pad` pixels around them; scroll in pixels, zoom (sp) in pixels per
//! staff space. Positions are in the view's pixels (its top left: 0, 0).

use crate::format::Scene;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub sp: f64,
}

impl Default for View {
    fn default() -> Self {
        View { scroll_x: 0.0, scroll_y: 0.0, sp: 8.0 }
    }
}

/// pixels per point
pub fn scale(sc: &Scene, v: &View) -> f64 {
    v.sp / sc.space as f64
}

/// a page's width and height in pixels
pub fn page_size(sc: &Scene, v: &View) -> (f64, f64) {
    let k = scale(sc, v);
    (sc.page_w as f64 * k, sc.page_h as f64 * k)
}

/// the row of pages, in pixels
pub fn row_width(sc: &Scene, v: &View) -> f64 {
    let (pw, _) = page_size(sc, v);
    let n = sc.count as f64;
    n * pw + (n - 1.0).max(0.0) * sc.gap as f64
}

/// the top left corner of page i (0-based)
pub fn page_pos(sc: &Scene, v: &View, view_w: f64, i: usize) -> (f64, f64) {
    let (pw, _) = page_size(sc, v);
    let left = (sc.pad as f64).max((view_w - row_width(sc, v)) / 2.0) - v.scroll_x;
    let top = sc.pad as f64 - v.scroll_y;
    (left + i as f64 * (pw + sc.gap as f64), top)
}

/// the scroll kept to where there's something to see (on whole pixels, as the Lua's)
pub fn clamp(sc: &Scene, v: &mut View, view_w: f64, view_h: f64) {
    let (_, ph) = page_size(sc, v);
    let pad = sc.pad as f64;
    let max_x = (row_width(sc, v) + 2.0 * pad - view_w).max(0.0);
    let max_y = (ph + 2.0 * pad - view_h).max(0.0);
    v.scroll_x = (v.scroll_x.min(max_x).max(0.0) + 0.5).floor();
    v.scroll_y = (v.scroll_y.min(max_y).max(0.0) + 0.5).floor();
}

/// zoom to sp (within the scene's limits), the point (ax, ay) of the view staying where it is
pub fn zoom(sc: &Scene, v: &mut View, sp: f64, ax: f64, ay: f64, view_w: f64, view_h: f64) {
    let sp = sp.min(sc.sp_max as f64).max(sc.sp_min as f64);
    let k = sp / v.sp;
    let pad = sc.pad as f64;
    // (across: the point under the mouse found from where the pages are, centred or not, and kept
    // there once they're wider than the view; while they fit, they stay centred)
    let (pw0, _) = page_size(sc, v);
    let cx = ax - page_pos(sc, v, view_w, 0).0;
    let cy = ay - (pad - v.scroll_y);
    let mut z = View { scroll_x: 0.0, scroll_y: 0.0, sp };
    let (pw1, _) = page_size(sc, &z);
    let left = page_pos(sc, &z, view_w, 0).0;
    z.scroll_x = left - (ax - row_point(cx, pw0, pw1, sc.gap as f64));
    z.scroll_y = pad + cy * k - ay;
    *v = z;
    clamp(sc, v, view_w, view_h);
}

/// a point `c` pixels into the row of pages (from the first page's left edge) at pages `pw0` wide,
/// where it is at pages `pw1` wide: the pages scale, the gaps between them don't
pub fn row_point(c: f64, pw0: f64, pw1: f64, gap: f64) -> f64 {
    if pw0 <= 0.0 {
        return c;
    }
    let k = pw1 / pw0;
    if c < 0.0 {
        return c * k;
    }
    let i = (c / (pw0 + gap)).floor();
    let u = c - i * (pw0 + gap);
    i * (pw1 + gap) + u.min(pw0) * k + (u - pw0).max(0.0)
}

/// the wheel: `steps` notches (120 a notch; less from a touchpad), at (mx, my) in the view.
/// Ctrl: zoom about the mouse; else down the page (across the pages while one fits top to bottom,
/// or with Shift).
pub fn wheel(sc: &Scene, v: &mut View, steps: f64, ctrl: bool, shift: bool, mx: f64, my: f64, view_w: f64, view_h: f64) {
    if ctrl {
        zoom(sc, v, v.sp * 1.1f64.powf(steps), mx, my, view_w, view_h);
        return;
    }
    let (_, ph) = page_size(sc, v);
    if !shift && ph + 2.0 * sc.pad as f64 <= view_h {
        v.scroll_x -= steps * 8.0 * v.sp;
    } else if !shift {
        v.scroll_y -= steps * 4.0 * v.sp;
    } else {
        v.scroll_x -= steps * 8.0 * v.sp;
    }
    clamp(sc, v, view_w, view_h);
}

/// the sideways wheel
pub fn hwheel(sc: &Scene, v: &mut View, steps: f64, view_w: f64, view_h: f64) {
    v.scroll_x += steps * 8.0 * v.sp;
    clamp(sc, v, view_w, view_h);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(count: usize) -> Scene {
        Scene { count, page_w: 595.0, page_h: 842.0, gap: 24.0, pad: 20.0, space: 5.0, sp_min: 1.5, sp_max: 30.0, ..Default::default() }
    }

    #[test]
    fn pages_centred_while_they_fit() {
        let sc = scene(2);
        let v = View { scroll_x: 0.0, scroll_y: 0.0, sp: 2.0 };   // (0.4 px per point: pages 238 x 336.8)
        let (x0, y0) = page_pos(&sc, &v, 1000.0, 0);
        let (x1, _) = page_pos(&sc, &v, 1000.0, 1);
        assert!((x0 - (1000.0 - (2.0 * 238.0 + 24.0)) / 2.0).abs() < 1e-9);
        assert!((x1 - x0 - (238.0 + 24.0)).abs() < 1e-9);
        assert_eq!(y0, 20.0);
    }

    #[test]
    fn clamp_and_zoom_like_the_lua() {
        let sc = scene(3);
        let mut v = View { scroll_x: -50.0, scroll_y: 1e6, sp: 10.0 };   // (2 px per point)
        clamp(&sc, &mut v, 800.0, 600.0);
        assert_eq!(v.scroll_x, 0.0);
        assert_eq!(v.scroll_y, (842.0f64 * 2.0 + 40.0 - 600.0).floor());
        // zoom: the point under the mouse stays (the Lua: scroll' = (scroll + a - pad) * k - (a - pad))
        let mut v = View { scroll_x: 300.0, scroll_y: 200.0, sp: 10.0 };
        zoom(&sc, &mut v, 12.0, 420.0, 320.0, 800.0, 600.0);
        assert_eq!(v.sp, 12.0);
        assert_eq!(v.scroll_x, ((300.0f64 + 400.0) * 1.2 - 400.0 + 0.5).floor());
        assert_eq!(v.scroll_y, ((200.0f64 + 300.0) * 1.2 - 300.0 + 0.5).floor());
        let mut v = View { scroll_x: 0.0, scroll_y: 0.0, sp: 10.0 };
        zoom(&sc, &mut v, 1000.0, 0.0, 0.0, 800.0, 600.0);
        assert_eq!(v.sp, 30.0);
    }

    /// the point under the mouse, on page i (0-based) at x across the page, as drawn
    fn screen_x(sc: &Scene, v: &View, view_w: f64, i: usize, x: f64) -> f64 {
        page_pos(sc, v, view_w, i).0 + x * page_size(sc, v).0
    }

    #[test]
    fn zoom_keeps_the_point_under_the_mouse_from_centred_pages_and_across_gaps() {
        // one page centred in a wide view (595 x 2 = 1190 px in 1400), zoomed until it's wider:
        // the point under the mouse stays (it was off by the centring: 85 px here)
        let sc = scene(1);
        let mut v = View { scroll_x: 0.0, scroll_y: 0.0, sp: 10.0 };
        let mx = screen_x(&sc, &v, 1400.0, 0, 0.6);
        zoom(&sc, &mut v, 12.0, mx, 300.0, 1400.0, 600.0);
        assert!((screen_x(&sc, &v, 1400.0, 0, 0.6) - mx).abs() <= 0.5, "{} for {}", screen_x(&sc, &v, 1400.0, 0, 0.6), mx);
        // while it still fits, centred whatever the mouse
        let mut v = View { scroll_x: 0.0, scroll_y: 0.0, sp: 8.0 };
        zoom(&sc, &mut v, 9.0, 100.0, 300.0, 1400.0, 600.0);
        assert_eq!(v.scroll_x, 0.0);
        // the third of four pages (24 px gaps that don't scale): kept under the mouse
        let sc = scene(4);
        let mut v = View { scroll_x: 2500.0, scroll_y: 0.0, sp: 10.0 };
        let mx = screen_x(&sc, &v, 800.0, 2, 0.25);
        zoom(&sc, &mut v, 11.0, mx, 300.0, 800.0, 600.0);
        assert!((screen_x(&sc, &v, 800.0, 2, 0.25) - mx).abs() <= 0.5, "{} for {}", screen_x(&sc, &v, 800.0, 2, 0.25), mx);
        // a point in the gap between two pages stays in it
        assert_eq!(row_point(1190.0 + 10.0, 1190.0, 1309.0, 24.0), 1309.0 + 10.0);
        assert_eq!(row_point(-20.0, 1190.0, 2380.0, 24.0), -40.0);
    }

    #[test]
    fn wheel_down_the_page_or_across() {
        let sc = scene(3);
        let mut v = View { scroll_x: 100.0, scroll_y: 100.0, sp: 10.0 };
        wheel(&sc, &mut v, -1.0, false, false, 0.0, 0.0, 800.0, 600.0);   // a page taller than the view: down
        assert_eq!((v.scroll_x, v.scroll_y), (100.0, 140.0));
        wheel(&sc, &mut v, -1.0, false, true, 0.0, 0.0, 800.0, 600.0);    // Shift: across
        assert_eq!((v.scroll_x, v.scroll_y), (180.0, 140.0));
        let mut small = View { scroll_x: 100.0, scroll_y: 0.0, sp: 2.0 };  // a page fits top to bottom: across
        wheel(&sc, &mut small, -1.0, false, false, 0.0, 0.0, 300.0, 600.0);
        assert_eq!(small.scroll_x, 116.0);
    }
}
