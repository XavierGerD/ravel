//! macOS-only C bridge. The Windows crate and backend are not modified.
use score_scene::{format, geometry, pixel};
mod fonts;
pub mod window;

use format::{Op, Overlay, Scene};
use geometry::View;
use std::collections::HashMap;
use score_core::render::{Fonts, MockFonts};
use std::ffi::{c_char, c_void, CStr, CString};

#[repr(C)]
pub struct Command {
    pub tag: u32,
    pub v: [f64; 8],
    pub points: *const f64,
    pub count: usize,
    pub face: *const c_char,
    pub text: *const c_char,
}
impl Command {
    fn new(tag: u32, values: &[f64]) -> Self {
        let mut c = Self {
            tag,
            v: [0.; 8],
            points: std::ptr::null(),
            count: 0,
            face: std::ptr::null(),
            text: std::ptr::null(),
        };
        c.v[..values.len()].copy_from_slice(values);
        c
    }
}
type Draw = unsafe extern "C" fn(*mut c_void, *const Command);
struct Prepared {
    op: Op,
    face: CString,
    text: CString,
    points: Vec<f64>,
}
#[derive(Default)]
struct List {
    ops: Vec<Prepared>,
    staff: Vec<(f32, f32)>,
    bounds: Option<[f32; 4]>,
}
impl List {
    fn new(ops: Vec<Op>) -> Self {
        let bounds = format::bounds(&ops);
        let mut staff = Vec::new();
        let ops = ops
            .into_iter()
            .map(|op| {
                let mut p = Prepared {
                    op,
                    face: CString::default(),
                    text: CString::default(),
                    points: Vec::new(),
                };
                match &p.op {
                    Op::Text { face, s, .. } | Op::Glyph { face, s, .. } => {
                        p.face = CString::new(face.replace('\0', "")).unwrap();
                        p.text = CString::new(s.replace('\0', "")).unwrap();
                    }
                    Op::Poly(pts) => {
                        p.points = pts
                            .iter()
                            .flat_map(|&(x, y)| [x as f64, y as f64])
                            .collect()
                    }
                    Op::Rect { y, w, h, .. } if *w > 4. * *h && *h < 0.5 => {
                        staff.push((y + h / 2., *h))
                    }
                    _ => {}
                }
                p
            })
            .collect();
        staff.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self { ops, staff, bounds }
    }
    unsafe fn draw(&self, ctx: *mut c_void, draw: Draw, snap: Option<f32>) {
        let mut color = [0., 0., 0., 1.];
        let mut clips = 0;
        draw(ctx, &Command::new(100, &[0., 0., 1.]));
        draw(ctx, &Command::new(0, &color));
        for p in &self.ops {
            let c = match &p.op {
                Op::Color(c) => {
                    color = c.map(|x| x as f64);
                    Command::new(0, &color)
                }
                Op::Rect { x, y, w, h } => {
                    let (x, y, w, h) = snap
                        .map(|k| {
                            pixel::snap_rect(
                                *x,
                                *y,
                                *w,
                                *h,
                                k,
                                color[0] > 0.9 && color[1] > 0.9 && color[2] > 0.9,
                            )
                        })
                        .unwrap_or((*x, *y, *w, *h));
                    Command::new(1, &[x as f64, y as f64, w as f64, h as f64])
                }
                Op::Line { x1, y1, x2, y2, w } => Command::new(
                    2,
                    &[*x1 as f64, *y1 as f64, *x2 as f64, *y2 as f64, *w as f64],
                ),
                Op::Poly(_) => {
                    let mut c = Command::new(3, &[]);
                    c.points = p.points.as_ptr();
                    c.count = p.points.len() / 2;
                    c
                }
                Op::Text {
                    size,
                    bold,
                    italic,
                    x,
                    y,
                    ..
                }
                | Op::Glyph {
                    em: size,
                    bold,
                    italic,
                    x,
                    y,
                    ..
                } => {
                    let glyph = matches!(p.op, Op::Glyph { .. });
                    let y = if glyph {
                        snap.map(|k| pixel::snap_glyph_y(*y, *size / 4., &self.staff, k))
                            .unwrap_or(*y)
                    } else {
                        *y
                    };
                    let x = if glyph {
                        snap.map(|k| (*x * k).round() / k).unwrap_or(*x)
                    } else {
                        *x
                    };
                    let mut c = Command::new(
                        if glyph { 5 } else { 4 },
                        &[
                            *size as f64,
                            *bold as u8 as f64,
                            *italic as u8 as f64,
                            x as f64,
                            y as f64,
                        ],
                    );
                    c.face = p.face.as_ptr();
                    c.text = p.text.as_ptr();
                    c
                }
                Op::Clip { x, y, w, h } => {
                    clips += 1;
                    Command::new(6, &[*x as f64, *y as f64, *w as f64, *h as f64])
                }
                Op::Unclip => {
                    if clips == 0 {
                        continue;
                    }
                    clips -= 1;
                    draw(ctx, &Command::new(7, &[]));
                    Command::new(0, &color)
                }
            };
            draw(ctx, &c);
        }
        for _ in 0..clips {
            draw(ctx, &Command::new(7, &[]));
        }
        draw(ctx, &Command::new(101, &[]));
    }
}

pub struct State {
    scene: Scene,
    view: View,
    lines: HashMap<i32, List>,
    decor: Vec<List>,
    overlay: Vec<(usize, List)>,
    /// the window's drawing, over everything (the overlay's W)
    window: List,
    /// the score's place in the window (w or h 0: no score), and the window's size
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    fw: f64,
    fh: f64,
    changed: bool,
}
unsafe fn text<'a>(s: *const c_char) -> &'a str {
    if s.is_null() {
        ""
    } else {
        CStr::from_ptr(s).to_str().unwrap_or("")
    }
}
#[no_mangle]
pub extern "C" fn score_mac_new() -> *mut State {
    Box::into_raw(Box::new(State {
        scene: Scene::default(),
        view: View::default(),
        lines: HashMap::new(),
        decor: Vec::new(),
        overlay: Vec::new(),
        window: List::default(),
        x: 0.,
        y: 0.,
        w: 0.,
        h: 0.,
        fw: 0.,
        fh: 0.,
        changed: false,
    }))
}
#[no_mangle]
pub unsafe extern "C" fn score_mac_free(s: *mut State) {
    if !s.is_null() {
        drop(Box::from_raw(s));
    }
}
#[no_mangle]
pub unsafe extern "C" fn score_mac_scene(s: *mut State, input: *const c_char) {
    let s = &mut *s;
    let mut scene = format::parse_scene(text(input));
    if scene.space <= 0. || !scene.space.is_finite() {
        return;
    }
    s.decor = scene
        .decor
        .iter_mut()
        .map(|ops| List::new(std::mem::take(ops)))
        .collect();
    s.scene = scene;
    // Drop unreferenced lines only when a scene changes; Lua can resend an evicted line.
    if s.lines.len() > 2048 {
        s.lines
            .retain(|id, _| s.scene.lines.iter().any(|p| p.id == *id));
    }
}
#[no_mangle]
pub unsafe extern "C" fn score_mac_line(s: *mut State, id: i32, input: *const c_char) {
    (*s).lines
        .insert(id, List::new(format::parse_ops(text(input))));
}
#[no_mangle]
pub unsafe extern "C" fn score_mac_has_line(s: *const State, id: i32) -> bool {
    (*s).lines.contains_key(&id)
}
#[no_mangle]
pub unsafe extern "C" fn score_mac_overlay(s: *mut State, input: *const c_char) {
    let Overlay { pages, window } = format::parse_overlay(text(input));
    (*s).overlay = pages
        .into_iter()
        .map(|(p, ops)| (p, List::new(ops)))
        .collect();
    (*s).window = List::new(window);
}
/// the window's size, which the view covers
#[no_mangle]
pub unsafe extern "C" fn score_mac_size(s: *mut State, w: f64, h: f64) {
    (*s).fw = w;
    (*s).fh = h;
}
/// the score's place in the window
#[no_mangle]
pub unsafe extern "C" fn score_mac_place(s: *mut State, x: f64, y: f64, w: f64, h: f64) {
    ((*s).x, (*s).y, (*s).w, (*s).h) = (x, y, w, h);
}
#[no_mangle]
pub unsafe extern "C" fn score_mac_set_view(s: *mut State, x: f64, y: f64, sp: f64) {
    if x.is_finite() && y.is_finite() && sp.is_finite() && sp > 0. {
        (*s).view = View {
            scroll_x: x,
            scroll_y: y,
            sp,
        };
        (*s).changed = false;
    }
}
#[no_mangle]
pub unsafe extern "C" fn score_mac_get_view(s: *mut State, out: *mut f64) -> bool {
    let s = &mut *s;
    std::ptr::copy_nonoverlapping(
        [s.view.scroll_x, s.view.scroll_y, s.view.sp].as_ptr(),
        out,
        3,
    );
    std::mem::replace(&mut s.changed, false)
}
#[no_mangle]
pub unsafe extern "C" fn score_mac_navigate(
    s: *mut State,
    kind: i32,
    a: f64,
    b: f64,
    x: f64,
    y: f64,
    ctrl: bool,
    shift: bool,
) {
    let s = &mut *s;
    if s.scene.count == 0 || ![a, b, x, y].iter().all(|v| v.is_finite()) {
        return;
    }
    match kind {
        0 => {
            geometry::wheel(&s.scene, &mut s.view, a, ctrl, shift, x, y, s.w, s.h);
            if b != 0. {
                geometry::hwheel(&s.scene, &mut s.view, b, s.w, s.h);
            }
        }
        1 => {
            let sp = s.view.sp * a;
            geometry::zoom(&s.scene, &mut s.view, sp, x, y, s.w, s.h);
        }
        _ => {
            s.view.scroll_x += a;
            s.view.scroll_y += b;
            geometry::clamp(&s.scene, &mut s.view, s.w, s.h);
        }
    }
    s.changed = true;
}
#[no_mangle]
pub unsafe extern "C" fn score_mac_draw(s: *const State, ctx: *mut c_void, draw: Draw) {
    let s = &*s;
    let emit = |tag, v: &[f64]| draw(ctx, &Command::new(tag, v));
    emit(0, &s.scene.ground.map(|x| x as f64));
    emit(1, &[0., 0., s.fw, s.fh]);
    if s.scene.count > 0 && s.w > 0. && s.h > 0. {
        // (the score kept to its place: the window's drawing around it)
        emit(6, &[s.x, s.y, s.w, s.h]);
        s.draw_score(ctx, draw);
        emit(7, &[]);
    }
    s.window.draw(ctx, draw, None);
}
impl State {
unsafe fn draw_score(&self, ctx: *mut c_void, draw: Draw) {
    let s = self;
    let emit = |tag, v: &[f64]| draw(ctx, &Command::new(tag, v));
    let k = geometry::scale(&s.scene, &s.view);
    let (pw, ph) = geometry::page_size(&s.scene, &s.view);
    let visible = |x: f64, y: f64, w: f64, h: f64| x < s.x + s.w && y < s.y + s.h && x + w > s.x && y + h > s.y;
    for page in 0..s.scene.count {
        let (x, y) = geometry::page_pos(&s.scene, &s.view, s.w, page);
        let (x, y) = (x.floor() + s.x.floor(), y.floor() + s.y.floor());
        if !visible(x, y, pw + 4., ph + 4.) {
            continue;
        }
        emit(0, &s.scene.shadow.map(|x| x as f64));
        emit(1, &[x + 2., y + 3., pw, ph]);
        emit(0, &s.scene.paper.map(|x| x as f64));
        emit(1, &[x, y, pw, ph]);
        emit(100, &[x, y, k]);
        if let Some(d) = s.decor.get(page) {
            d.draw(ctx, draw, None);
        }
        emit(101, &[]);
        for pl in s.scene.lines.iter().filter(|p| p.page == page) {
            if let Some(line) = s.lines.get(&pl.id) {
                let (lx, ly) = ((x + pl.x as f64 * k).round(), (y + pl.y as f64 * k).round());
                if let Some(b) = line.bounds {
                    if !visible(
                        lx + b[0] as f64 * k,
                        ly + b[1] as f64 * k,
                        (b[2] - b[0]) as f64 * k,
                        (b[3] - b[1]) as f64 * k,
                    ) {
                        continue;
                    }
                }
                emit(100, &[lx, ly, k]);
                line.draw(ctx, draw, Some(k as f32));
                emit(101, &[]);
            }
        }
    }
    for (page, ops) in &s.overlay {
        let (x, y) = geometry::page_pos(&s.scene, &s.view, s.w, *page);
        emit(100, &[x.floor() + s.x.floor(), y.floor() + s.y.floor(), k]);
        ops.draw(ctx, draw, None);
        emit(101, &[]);
    }
}
}

// ---------------------------------------------------------------------------------- the core --
// The core's ScoreCore_* API (score_ffi, as the Windows view's DLL has it), registered with REAPER
// by the extension, given the view's text measurement (CoreText) and the view itself to send its
// lines to. The Objective-C hands its functions over at registration (so this crate's own tests
// link without it).

/// what the extension gives the core (each may be missing: then as without a platform)
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CoreHooks {
    /// a text's width as the view draws it (`px`: the font's ascent plus descent, as REAPER's gfx
    /// sizes fonts); false when there is no such font
    pub measure: Option<
        unsafe extern "C" fn(*const c_char, f64, bool, bool, *const c_char, *mut f64) -> bool,
    >,
    /// whether the view is there
    pub view_ready: Option<extern "C" fn() -> bool>,
    /// whether the view still has a line, by id
    pub has_line: Option<extern "C" fn(i32) -> bool>,
    /// a line's drawing given to the view, by id
    pub set_line: Option<unsafe extern "C" fn(i32, *const c_char)>,
    /// the editor's window (window.rs)
    pub window: window::Hooks,
}
static HOOKS: std::sync::Mutex<CoreHooks> = std::sync::Mutex::new(CoreHooks {
    measure: None,
    view_ready: None,
    has_line: None,
    set_line: None,
    window: window::Hooks::NONE,
});
fn hooks() -> CoreHooks {
    *HOOKS.lock().unwrap_or_else(|e| e.into_inner())
}

/// text measured by CoreText (the fake REAPER's where a font isn't there, as DirectWrite does)
struct ViewFonts;
impl Fonts for ViewFonts {
    fn measure(&self, face: &str, px: f64, bold: bool, italic: bool, s: &str) -> (f64, f64) {
        let fallback = || MockFonts.measure(face, px, bold, italic, s);
        let (Some(measure), Ok(f), Ok(t)) = (
            hooks().measure,
            CString::new(face.replace('\0', "")),
            CString::new(s.replace('\0', "")),
        ) else {
            return fallback();
        };
        let mut w = 0.;
        if unsafe { measure(f.as_ptr(), px, bold, italic, t.as_ptr(), &mut w) } && w.is_finite() {
            (w, px)
        } else {
            fallback()
        }
    }
    fn has(&self, face: &str) -> bool {
        let (Some(measure), Ok(f)) = (hooks().measure, CString::new(face.replace('\0', ""))) else {
            return true;
        };
        let mut w = 0.;
        unsafe { measure(f.as_ptr(), 10., false, false, c"".as_ptr(), &mut w) }
    }
}
fn view_fonts() -> Option<Box<dyn Fonts>> {
    hooks().measure.map(|_| Box::new(ViewFonts) as Box<dyn Fonts>)
}
fn view_ready() -> bool {
    hooks().view_ready.is_some_and(|f| f())
}
fn has_line(id: i32) -> bool {
    hooks().has_line.is_some_and(|f| f(id))
}
fn set_line(id: i32, text: &str) {
    if let (Some(f), Ok(t)) = (hooks().set_line, CString::new(text.replace('\0', ""))) {
        unsafe { f(id, t.as_ptr()) }
    }
}

/// REAPER's `Register` (as `reaper_plugin_info_t` has it)
pub type Register = unsafe extern "C" fn(*const c_char, *mut c_void) -> i32;

/// The editor's action registered with REAPER; none: removed, as the extension is unloaded
#[no_mangle]
pub extern "C" fn score_mac_action(reg: Option<Register>) {
    match reg { Some(r) => score_ffi::action::install(r), None => score_ffi::action::remove() }
}

/// The core installed with the extension's hooks, then each ScoreCore_* function registered with
/// REAPER (API_, APIdef_, APIvararg_, as the Windows view does). The number registered.
#[no_mangle]
pub unsafe extern "C" fn score_mac_register_core(reg: Option<Register>, h: *const CoreHooks) -> i32 {
    let Some(reg) = reg else { return 0 };
    if !h.is_null() {
        *HOOKS.lock().unwrap_or_else(|e| e.into_inner()) = *h;
    }
    score_ffi::install(score_ffi::Platform {
        fonts: view_fonts,
        view_ready,
        has_line,
        set_line,
    });
    let mut n = 0;
    for (name, func, vararg, def) in score_ffi::apis() {
        let api = CString::new(format!("API_{name}")).unwrap();
        let defn = CString::new(format!("APIdef_{name}")).unwrap();
        let var = CString::new(format!("APIvararg_{name}")).unwrap();
        // (the definition's \0 separators stay: handed over as bytes, kept for REAPER)
        let text: &'static [u8] = Box::leak(def.as_bytes().to_vec().into_boxed_slice());
        reg(api.as_ptr(), func);
        reg(defn.as_ptr(), text.as_ptr() as *mut c_void);
        reg(var.as_ptr(), vararg);
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lifetime_navigation_and_overlay_coordinates() {
        unsafe {
            let s = score_mac_new();
            score_mac_scene(s, c"G 2 595 842 24 20 5 1.5 30\nI 1 50 60 7".as_ptr());
            score_mac_size(s, 880., 690.);
            score_mac_place(s, 80., 90., 800., 600.);
            score_mac_set_view(s, 100., 100., 10.);
            score_mac_line(
                s,
                7,
                c"C 0 0 0 1\nR 0 0 200 0.1\nE Leland 8 0 0 2 30 c593".as_ptr(),
            );
            assert!(score_mac_has_line(s, 7));
            assert!(!score_mac_has_line(s, 8));
            score_mac_navigate(s, 0, -1., 0., 400., 300., false, false);
            let mut v = [0.; 3];
            assert!(score_mac_get_view(s, v.as_mut_ptr()));
            assert_eq!(v, [100., 140., 10.]);
            assert!(!score_mac_get_view(s, v.as_mut_ptr()));
            score_mac_overlay(s, c"P 1\nC 1 0 0 1\nR 0 0 2 2\nW\nC 1 0 0 1\nR 12 13 14 15".as_ptr());
            unsafe extern "C" fn collect(ctx: *mut c_void, c: *const Command) {
                let out = &mut *(ctx as *mut Vec<(u32, [f64; 8])>);
                out.push(((*c).tag, (*c).v));
            }
            let mut cmds = Vec::<(u32, [f64; 8])>::new();
            score_mac_draw(s, &mut cmds as *mut _ as *mut c_void, collect);
            assert!(cmds.iter().any(|(t, v)| *t == 5 && v[0] == 8.));
            assert_eq!(
                cmds.iter().filter(|(t, _)| *t == 100).count(),
                cmds.iter().filter(|(t, _)| *t == 101).count()
            );
            let last = cmds.iter().rfind(|(t, _)| *t == 1).unwrap();
            assert_eq!(&last.1[..4], &[12., 13., 14., 15.]);
            // the window's ground, then the score kept to its place, its first page there
            assert_eq!(&cmds[1].1[..4], &[0., 0., 880., 690.]);
            assert_eq!((cmds[2].0, &cmds[2].1[..4]), (6, &[80., 90., 800., 600.][..]));
            let page = cmds.iter().find(|(t, _)| *t == 100).unwrap().1;
            let sc = &(*s).scene;
            let (x, y) = geometry::page_pos(sc, &(*s).view, 800., 0);
            assert_eq!((page[0], page[1]), (x.floor() + 80., y.floor() + 90.));
            // no score: the ground and the window's drawing alone
            score_mac_place(s, 0., 0., 0., 0.);
            cmds.clear();
            score_mac_draw(s, &mut cmds as *mut _ as *mut c_void, collect);
            assert_eq!(cmds.iter().map(|c| c.0).filter(|t| *t < 100).collect::<Vec<_>>(), [0, 1, 0, 0, 1]);
            score_mac_free(s);
        }
    }
}
