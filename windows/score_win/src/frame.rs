//! A frame of the view: the ground, the pages in view (their paper, their own drawing, their lines),
//! the overlays, and (the editor's own window: the score in its area) the window's drawing. Drawn onto a device context: the window's swap chain, or a bitmap (offscreen.rs).
//! Each line's drawing is recorded as a command list for the zoom (its staff lines and paper on
//! whole pixels: render::snap_rect), placed on a whole pixel, and recorded again when the zoom changes.

use std::collections::HashMap;

use windows::core::Result;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;

use score_scene::format::{Op, Overlay, Scene};
use score_scene::geometry::{self, View};
use crate::render::{draw_ops, Brushes, Factories, Fonts};

/// A line's drawing, in page units (its origin where the scene places it).
pub struct Line {
    pub ops: Vec<Op>,
    pub bounds: Option<[f32; 4]>,
}

impl Line {
    pub fn parse(text: &str) -> Line {
        let ops = score_scene::format::parse_ops(text);
        let bounds = score_scene::format::bounds(&ops);
        Line { ops, bounds }
    }
}

/// What a device context keeps between frames: brushes, the lines' and pages' command lists.
#[derive(Default)]
pub struct Cache {
    pub brushes: Brushes,
    pub lists: HashMap<i32, ID2D1CommandList>,
    /// the zoom the lines' command lists were recorded for (pixels per page unit)
    pub lists_k: f32,
    pub decor: Vec<Option<ID2D1CommandList>>,
}

/// A drawing list as a command list (drawn later with any transform), the context's target kept.
fn record(ctx: &ID2D1DeviceContext, f: &Factories, fonts: &mut Fonts, brushes: &mut Brushes, ops: &[Op], snap: Option<f32>) -> Result<ID2D1CommandList> {
    unsafe {
        let target = ctx.GetTarget()?;
        let list = ctx.CreateCommandList()?;
        ctx.SetTarget(&list);
        ctx.BeginDraw();
        ctx.SetTransform(&Matrix3x2::identity());
        let r = draw_ops(ctx, &f.base(), fonts, brushes, ops, snap);
        let e = ctx.EndDraw(None, None);
        ctx.SetTarget(&target);
        r?;
        e?;
        list.Close()?;
        Ok(list)
    }
}

fn mat(k: f32, x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x, M32: y }
}

/// Where the score goes in the frame (the window): its rect (x, y, w, h: the frame's pixels; w or h 0: no
/// score), and the frame's own size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub fw: f64,
    pub fh: f64,
}

impl Default for Area {
    fn default() -> Self {
        Area::whole(0.0, 0.0)
    }
}

impl Area {
    /// the score the whole frame, w x h
    pub fn whole(w: f64, h: f64) -> Area {
        Area { x: 0.0, y: 0.0, w, h, fw: w, fh: h }
    }
}

/// Draw the frame onto the context's target: the ground, the score in its area (the pages, what's
/// over them on the pages), then the window's drawing (the frame's pixels).
#[allow(clippy::too_many_arguments)]
pub fn draw(ctx: &ID2D1DeviceContext, f: &Factories, fonts: &mut Fonts, cache: &mut Cache, scene: &Scene, view: &View, lines: &HashMap<i32, Line>, overlay: &Overlay, area: Area) -> Result<()> {
    let (w, h) = (area.w, area.h);
    let score = w > 0.0 && h > 0.0;
    let k = geometry::scale(scene, view);
    let kf = k as f32;
    let (pw, ph) = geometry::page_size(scene, view);
    // (in the frame's pixels: the score's area)
    let visible = |x: f64, y: f64, bw: f64, bh: f64| score && x < area.x + w && y < area.y + h && x + bw > area.x && y + bh > area.y;
    // (pages on whole pixels, as the Lua's: their edges sharp)
    let page_at = |i: usize| {
        let (x, y) = geometry::page_pos(scene, view, w, i);
        (x.floor() + area.x.floor(), y.floor() + area.y.floor())
    };

    // what's on the pages in view, recorded first (not inside the frame's drawing)
    if cache.decor.len() != scene.count {
        cache.decor = vec![None; scene.count];
    }
    for i in 0..scene.count {
        let (x, y) = page_at(i);
        if visible(x, y, pw, ph) && cache.decor[i].is_none() && !scene.decor[i].is_empty() {
            cache.decor[i] = Some(record(ctx, f, fonts, &mut cache.brushes, &scene.decor[i], None)?);
        }
    }
    if cache.lists_k != kf {                       // (another zoom: the lines recorded again for it)
        cache.lists.clear();
        cache.lists_k = kf;
    }
    for pl in &scene.lines {
        let (x, y) = page_at(pl.page);
        if !visible(x, y, pw, ph) || cache.lists.contains_key(&pl.id) {
            continue;
        }
        if let Some(line) = lines.get(&pl.id) {
            let l = record(ctx, f, fonts, &mut cache.brushes, &line.ops, Some(kf))?;
            cache.lists.insert(pl.id, l);
        }
    }

    unsafe {
        ctx.BeginDraw();
        ctx.SetTransform(&Matrix3x2::identity());
        let g = scene.ground;
        ctx.Clear(Some(&D2D1_COLOR_F { r: g[0], g: g[1], b: g[2], a: 1.0 }));
        let base = f.base();
        let r = (|| -> Result<()> {
            // (the score kept to its area: the window's drawing around it)
            if score {
                let (x, y) = (area.x as f32, area.y as f32);
                ctx.PushAxisAlignedClip(&D2D_RECT_F { left: x, top: y, right: x + w as f32, bottom: y + h as f32 }, D2D1_ANTIALIAS_MODE_ALIASED);
            }
            for i in 0..scene.count {
                if !score {
                    break;
                }
                let (x, y) = page_at(i);
                if !visible(x, y, pw + 4.0, ph + 4.0) {
                    continue;
                }
                let (x, y) = (x as f32, y as f32);
                ctx.SetTransform(&Matrix3x2::identity());
                let shadow = cache.brushes.get(ctx, scene.shadow)?;
                ctx.FillRectangle(&D2D_RECT_F { left: x + 2.0, top: y + 3.0, right: x + 2.0 + pw as f32, bottom: y + 3.0 + ph as f32 }, &shadow);
                let paper = cache.brushes.get(ctx, scene.paper)?;
                ctx.FillRectangle(&D2D_RECT_F { left: x, top: y, right: x + pw as f32, bottom: y + ph as f32 }, &paper);
                if let Some(Some(l)) = cache.decor.get(i) {
                    ctx.SetTransform(&mat(kf, x, y));
                    ctx.DrawImage(l, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                }
                for pl in scene.lines.iter().filter(|pl| pl.page == i) {
                    let (lx, ly) = ((x + pl.x * kf).round(), (y + pl.y * kf).round());   // (on a whole pixel: see snap_rect)
                    if let Some(b) = lines.get(&pl.id).and_then(|l| l.bounds) {
                        let (bx, by) = (lx + b[0] * kf, ly + b[1] * kf);
                        if !visible(bx as f64, by as f64, ((b[2] - b[0]) * kf) as f64, ((b[3] - b[1]) * kf) as f64) {
                            continue;
                        }
                    }
                    if let Some(l) = cache.lists.get(&pl.id) {
                        ctx.SetTransform(&mat(kf, lx, ly));
                        ctx.DrawImage(l, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
                    }
                }
            }
            // over the score, on its pages (page units)
            if score {
                for (p, ops) in &overlay.pages {
                    let (x, y) = page_at(*p);
                    ctx.SetTransform(&mat(kf, x as f32, y as f32));
                    draw_ops(ctx, &base, fonts, &mut cache.brushes, ops, None)?;
                }
                ctx.PopAxisAlignedClip();
            }
            // the window's drawing, over everything
            ctx.SetTransform(&Matrix3x2::identity());
            draw_ops(ctx, &base, fonts, &mut cache.brushes, &overlay.window, None)
        })();
        let e = ctx.EndDraw(None, None);
        r?;
        e?;
    }
    Ok(())
}
