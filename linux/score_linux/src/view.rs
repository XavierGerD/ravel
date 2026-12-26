//! The score view (score_mac's lib.rs and score_win's window.rs are the others): what the editor sends to draw (the
//! scene, each line's drawing kept by id, what's over them), its scroll and zoom, and the whole of the window drawn
//! from them: the ground, the score in its place (each page, its own drawing, its lines), the window's own drawing
//! over all. A line is drawn once at a zoom into a pixmap of its own, which then goes wherever the scroll puts it.
//! The wheel, a pinch, the middle button's drag and Alt + the left's over the score move the view at once
//! (`navigate`), as on the other systems.

use std::collections::HashMap;

use score_scene::format::{self, Op, Overlay, Scene};
use score_scene::geometry::{self, View};
use tiny_skia::{FillRule, Mask, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Rect, Transform};

use crate::fonts::Fonts;
use crate::paint::{draw_ops, fill_rect};

/// a line's drawing, its extent (page units)
struct Line { ops: Vec<Op>, bounds: Option<[f32; 4]> }

/// a line drawn at a zoom: its pixmap, where its top left is from the line's place (pixels)
struct Drawn { k: f64, at: (i32, i32), pixmap: Option<Pixmap>, used: u64 }

/// the view dragged: from where, the scroll then
struct Pan { x: f64, y: f64, sx: f64, sy: f64 }

/// what moves the view (the window's pixels)
pub enum Nav {
    /// the wheel, in notches (up, across), with Ctrl or Shift
    Wheel { x: f64, y: f64, up: f64, across: f64, ctrl: bool, shift: bool },
    /// a touchpad's pinch: the zoom multiplied
    Pinch { x: f64, y: f64, by: f64 },
    /// a button pressed (the middle, or the left with Alt): a drag begins over the score
    Press { x: f64, y: f64 },
    Move { x: f64, y: f64 },
    Release,
}

#[derive(Default)]
pub struct State {
    scene: Scene,
    view: View,
    lines: HashMap<i32, Line>,
    drawn: HashMap<i32, Drawn>,
    frames: u64,
    decor: Vec<Vec<Op>>,
    overlay: Vec<(usize, Vec<Op>)>,
    window: Vec<Op>,
    /// the score's place in the window (w or h 0: no score)
    rect: [f64; 4],
    /// the window's size, as last drawn
    size: (f64, f64),
    changed: bool,
    pan: Option<Pan>,
}

/// the lines' pixmaps kept, at most (the others drawn again when they're seen)
const KEPT: usize = 400;
/// a line's pixmap, at most (pixels): larger, it's drawn straight onto the window each time
const BIGGEST: u64 = 24_000_000;

impl State {
    pub fn set_scene(&mut self, text: &str) {
        let mut scene = format::parse_scene(text);
        if scene.space <= 0.0 || !scene.space.is_finite() { return }
        self.decor = std::mem::take(&mut scene.decor);
        self.scene = scene;
        // (lines no scene places dropped once there are many: the editor sends one again when it's missing)
        if self.lines.len() > 2048 {
            let placed: std::collections::HashSet<i32> = self.scene.lines.iter().map(|p| p.id).collect();
            self.lines.retain(|id, _| placed.contains(id));
            self.drawn.retain(|id, _| placed.contains(id));
        }
    }
    pub fn set_line(&mut self, id: i32, text: &str) {
        let ops = format::parse_ops(text);
        let bounds = format::bounds(&ops);
        self.lines.insert(id, Line { ops, bounds });
        self.drawn.remove(&id);
    }
    pub fn has_line(&self, id: i32) -> bool { self.lines.contains_key(&id) }
    pub fn set_overlay(&mut self, text: &str) {
        let Overlay { pages, window } = format::parse_overlay(text);
        self.overlay = pages;
        self.window = window;
    }
    pub fn set_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.rect = [x as f64, y as f64, w.max(0) as f64, h.max(0) as f64];
        if w <= 0 || h <= 0 { self.pan = None }
    }
    pub fn set_view(&mut self, x: f64, y: f64, sp: f64) {
        if x.is_finite() && y.is_finite() && sp.is_finite() && sp > 0.0 {
            self.view = View { scroll_x: x, scroll_y: y, sp };
            self.changed = false;
        }
    }
    /// the scroll and the zoom; whether the view moved them since it was last asked or told
    pub fn get_view(&mut self) -> (f64, f64, f64, bool) {
        let v = self.view;
        (v.scroll_x, v.scroll_y, v.sp, std::mem::replace(&mut self.changed, false))
    }
    pub fn panning(&self) -> bool { self.pan.is_some() }
    /// the point in the score (from its top left), when (x, y) in the window is over it
    fn in_score(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let [rx, ry, rw, rh] = self.rect;
        (self.scene.count > 0 && rw > 0.0 && rh > 0.0 && x >= rx && x < rx + rw && y >= ry && y < ry + rh).then(|| (x - rx, y - ry))
    }
    /// What moves the view done: whether it was the view's (else it's the editor's)
    pub fn navigate(&mut self, n: Nav) -> bool {
        let (vw, vh) = (self.rect[2], self.rect[3]);
        match n {
            Nav::Wheel { x, y, up, across, ctrl, shift } => {
                let Some((mx, my)) = self.in_score(x, y) else { return false };
                let (sc, v) = (&self.scene, &mut self.view);
                if up != 0.0 { geometry::wheel(sc, v, up, ctrl, shift, mx, my, vw, vh) }
                if across != 0.0 { geometry::hwheel(sc, v, across, vw, vh) }
            }
            Nav::Pinch { x, y, by } => {
                let Some((mx, my)) = self.in_score(x, y) else { return false };
                let (sc, v) = (&self.scene, &mut self.view);
                if by.is_finite() && by > 0.0 { geometry::zoom(sc, v, v.sp * by, mx, my, vw, vh) }
            }
            Nav::Press { x, y } => {
                if self.in_score(x, y).is_none() { return false }
                self.pan = Some(Pan { x, y, sx: self.view.scroll_x, sy: self.view.scroll_y });
                return true;
            }
            Nav::Move { x, y } => {
                let Some(p) = &self.pan else { return false };
                let (sc, v) = (&self.scene, &mut self.view);
                v.scroll_x = p.sx - (x - p.x);
                v.scroll_y = p.sy - (y - p.y);
                geometry::clamp(sc, v, vw, vh);
            }
            Nav::Release => return self.pan.take().is_some(),
        }
        self.changed = true;
        true
    }

    /// The window drawn, all of it (`px`: its pixels)
    pub fn paint(&mut self, px: &mut PixmapMut, fonts: &mut Fonts) {
        self.frames += 1;
        let (w, h) = (px.width() as f32, px.height() as f32);
        self.size = (w as f64, h as f64);
        fill_rect(px, 0.0, 0.0, w, h, self.scene.ground, Transform::identity(), None);
        let [rx, ry, rw, rh] = self.rect;
        if self.scene.count > 0 && rw > 0.0 && rh > 0.0 {
            // (the score kept to its place: the window's drawing around it)
            let mut clip = Mask::new(px.width(), px.height());
            if let (Some(m), Some(r)) = (clip.as_mut(), Rect::from_xywh(rx as f32, ry as f32, rw as f32, rh as f32)) {
                m.fill_path(&PathBuilder::from_rect(r), FillRule::Winding, false, Transform::identity());
            }
            self.paint_score(px, fonts, clip.as_ref());
        }
        draw_ops(px, fonts, &self.window, Transform::identity(), None, None);
    }

    fn paint_score(&mut self, px: &mut PixmapMut, fonts: &mut Fonts, clip: Option<&Mask>) {
        let [rx, ry, rw, rh] = self.rect;
        let (sc, view) = (&self.scene, self.view);
        let k = geometry::scale(sc, &view);
        let (pw, ph) = geometry::page_size(sc, &view);
        let visible = |x: f64, y: f64, w: f64, h: f64| x < rx + rw && y < ry + rh && x + w > rx && y + h > ry;
        let page_at = |page: usize| { let (x, y) = geometry::page_pos(sc, &view, rw, page); (x.floor() + rx.floor(), y.floor() + ry.floor()) };
        let page_t = |x: f64, y: f64| Transform::from_translate(x as f32, y as f32).pre_scale(k as f32, k as f32);
        for page in 0..sc.count {
            let (x, y) = page_at(page);
            if !visible(x, y, pw + 4.0, ph + 4.0) { continue }
            fill_rect(px, (x + 2.0) as f32, (y + 3.0) as f32, pw as f32, ph as f32, sc.shadow, Transform::identity(), clip);
            fill_rect(px, x as f32, y as f32, pw as f32, ph as f32, sc.paper, Transform::identity(), clip);
            if let Some(d) = self.decor.get(page) { draw_ops(px, fonts, d, page_t(x, y), clip, None) }
            for pl in sc.lines.iter().filter(|p| p.page == page) {
                let Some(line) = self.lines.get(&pl.id) else { continue };
                let (lx, ly) = ((x + pl.x as f64 * k).round(), (y + pl.y as f64 * k).round());
                let Some(b) = line.bounds else { continue };
                if !visible(lx + b[0] as f64 * k, ly + b[1] as f64 * k, (b[2] - b[0]) as f64 * k, (b[3] - b[1]) as f64 * k) { continue }
                let d = self.drawn.entry(pl.id).or_insert(Drawn { k: -1.0, at: (0, 0), pixmap: None, used: 0 });
                d.used = self.frames;
                if d.k != k {
                    // (its extent at this zoom, a pixel more each way for what's smoothed)
                    let (x0, y0) = ((b[0] as f64 * k).floor() as i32 - 2, (b[1] as f64 * k).floor() as i32 - 2);
                    let (x1, y1) = ((b[2] as f64 * k).ceil() as i32 + 2, (b[3] as f64 * k).ceil() as i32 + 2);
                    let (dw, dh) = ((x1 - x0).max(1) as u32, (y1 - y0).max(1) as u32);
                    d.k = k;
                    d.at = (x0, y0);
                    d.pixmap = None;
                    if dw as u64 * dh as u64 <= BIGGEST {
                        if let Some(mut p) = Pixmap::new(dw, dh) {
                            let t = Transform::from_translate(-x0 as f32, -y0 as f32).pre_scale(k as f32, k as f32);
                            draw_ops(&mut p.as_mut(), fonts, &line.ops, t, None, Some(k as f32));
                            d.pixmap = Some(p);
                        }
                    }
                }
                match &d.pixmap {
                    Some(p) => px.draw_pixmap(lx as i32 + d.at.0, ly as i32 + d.at.1, p.as_ref(), &PixmapPaint::default(), Transform::identity(), clip),
                    None => draw_ops(px, fonts, &line.ops, page_t(lx, ly), clip, Some(k as f32)),
                }
            }
        }
        for (page, ops) in &self.overlay {
            let (x, y) = page_at(*page);
            draw_ops(px, fonts, ops, page_t(x, y), clip, None);
        }
        // (the pixmaps of lines not seen for longest let go)
        if self.drawn.len() > KEPT {
            let mut used: Vec<u64> = self.drawn.values().map(|d| d.used).collect();
            used.sort_unstable();
            let keep = used[used.len() - KEPT];
            self.drawn.retain(|_, d| d.used >= keep);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_and_drawing() {
        let mut s = State::default();
        s.set_scene("G 2 595 842 24 20 5 1.5 30\nB 0.25 0.26 0.3\nW 1 1 1\nS 0 0 0 0.3\nI 1 50 60 7");
        s.set_rect(80, 90, 800, 600);
        s.set_view(100.0, 100.0, 10.0);
        s.set_line(7, "C 0 0 0 1\nR 0 0 200 0.1\nE Leland 8 0 0 2 30 ee8190");
        assert!(s.has_line(7) && !s.has_line(8));
        assert!(!s.navigate(Nav::Wheel { x: 10.0, y: 10.0, up: -1.0, across: 0.0, ctrl: false, shift: false }), "outside the score: the editor's");
        assert!(s.navigate(Nav::Wheel { x: 400.0, y: 300.0, up: -1.0, across: 0.0, ctrl: false, shift: false }));
        assert_eq!(s.get_view(), (100.0, 140.0, 10.0, true));
        assert!(!s.get_view().3);
        assert!(s.navigate(Nav::Press { x: 400.0, y: 300.0 }) && s.panning());
        assert!(s.navigate(Nav::Move { x: 390.0, y: 280.0 }));
        assert_eq!(s.get_view().1, 160.0);
        assert!(s.navigate(Nav::Release) && !s.panning() && !s.navigate(Nav::Release));
        s.set_overlay("P 1\nC 1 0 0 1\nR 0 0 2 2\nW\nC 0 0 1 1\nR 12 13 14 15");
        let mut p = Pixmap::new(880, 690).unwrap();
        let mut f = Fonts::new(false);
        s.paint(&mut p.as_mut(), &mut f);
        let c = |x, y| { let c = p.pixel(x, y).unwrap(); [c.red(), c.green(), c.blue()] };
        assert_eq!(c(20, 20), [0, 0, 255], "the window's own drawing");
        assert!(c(5, 5).iter().zip([64u8, 66, 77]).all(|(a, b)| a.abs_diff(b) <= 1), "the ground, {:?}", c(5, 5));
        let paper = (90..690).flat_map(|y| (80..880).map(move |x| (x, y))).filter(|&(x, y)| c(x, y) == [255, 255, 255]).count();
        assert!(paper > 1000, "a page, {paper} pixels");
        let ink = (90..690).flat_map(|y| (80..880).map(move |x| (x, y))).filter(|&(x, y)| c(x, y) == [0, 0, 0]).count();
        assert!(ink > 10, "the line's drawing, {ink} pixels");
        assert_eq!(s.drawn.len(), 1, "the line drawn once, kept");
    }
}
