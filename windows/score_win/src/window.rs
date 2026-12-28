//! The view's window: a child of the Score Editor's window (the script's gfx window, or the editor's own:
//! editor_window.rs), covering all of its inside: the score in its place (set_rect), what the window shows
//! around it and over it (the toolbar, the palette, the notices, the dialogs: the core's above.rs) in the
//! window's pixels (the overlay's W). Transparent to the mouse (clicks, drags and the keys go to the script
//! as before), but the wheel, Ctrl+wheel (a touchpad's pinch), the middle button's drag and Alt+drag over
//! the score are taken from the script's window (subclassed) and pan / zoom the view at once. Drawn with
//! Direct2D on a DXGI swap chain: each line of music a command list (recorded once, drawn at any
//! zoom), the pages and the overlays each frame.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

use score_scene::format::{self, Overlay, Scene};
use crate::frame::{self, Cache, Line};
use score_scene::geometry::{self, View};
use crate::render::{Factories, Fonts};

const CLASS: PCWSTR = w!("ScoreEditorScoreView");
const SUBCLASS_ID: usize = 0x5C0E;

/// The device's: the swap chain, its target, the brushes and command lists.
struct Surface {
    ctx: ID2D1DeviceContext,
    swap: IDXGISwapChain1,
    target: Option<ID2D1Bitmap1>,
    size: (u32, u32),
    cache: Cache,
}

struct Pan {
    x: i32,
    y: i32,
    sx: f64,
    sy: f64,
}

struct State {
    hinst: HINSTANCE,
    parent: HWND,
    child: HWND,
    /// the score's place in the window (0 wide or high: no score)
    rect: (i32, i32, i32, i32),
    scene: Scene,
    scene_text: String,
    lines: HashMap<i32, Line>,
    /// each line's text as sent (for dump)
    line_texts: HashMap<i32, String>,
    overlay: Overlay,
    overlay_text: String,
    view: View,
    changed: bool,
    pan: Option<Pan>,
    /// a modal over the score (a video being exported): its scrolling, zooming and panning ignored
    locked: bool,
    factories: Option<Factories>,
    fonts: Option<Fonts>,
    surface: Option<Surface>,
    /// frames that couldn't be drawn in a row (3: the view gives up, the script draws the pages)
    failures: u32,
    painted: u64,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// The state, if it isn't in use already (a window message arriving while an API call holds it).
fn with<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

pub fn init(hinst: HINSTANCE) {
    unsafe {
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(child_proc),
            hInstance: hinst,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
    }
    STATE.with(|s| {
        *s.borrow_mut() = Some(State {
            hinst,
            parent: HWND::default(),
            child: HWND::default(),
            rect: (0, 0, 0, 0),
            scene: Scene::default(),
            scene_text: String::new(),
            lines: HashMap::new(),
            line_texts: HashMap::new(),
            overlay: Overlay::default(),
            overlay_text: String::new(),
            view: View::default(),
            changed: false,
            pan: None,
            locked: false,
            factories: None,
            fonts: None,
            surface: None,
            failures: 0,
            painted: 0,
        })
    });
}

// ---- the API ----

/// whether the view is being dragged (the middle button or Alt + the left held over it): the script
/// doesn't see those buttons (the view takes them), and doesn't follow playback meanwhile
pub fn panning() -> bool {
    with(|s| s.pan.is_some()).unwrap_or(false)
}

/// locked (a modal over the score: a video being exported) or not: meanwhile the wheel, the middle button and Alt +
/// the left over the view are taken and ignored, neither scrolling, zooming nor panning it (nor passed on)
pub fn set_locked(on: bool) {
    let held = with(|s| {
        s.locked = on;
        on && s.pan.take().is_some()
    });
    if held == Some(true) {
        unsafe {
            let _ = ReleaseCapture();
        }
    }
}

/// The view put in the editor's window (editor_window.rs; it's made again when it's docked or floated), or in
/// `parent`: whether it's there. Cheap when it is already.
pub fn attach() -> bool { crate::editor_window::open_hwnd().is_some_and(attach_to) }
pub fn attach_to(parent: HWND) -> bool {
    if with(|s| s.failures >= 3).unwrap_or(false) {
        detach();
        return false;
    }
    if with(|s| s.parent == parent && unsafe { IsWindow(s.child).as_bool() }).unwrap_or(false) {
        return true;
    }
    detach();
    let hinst = with(|s| s.hinst).unwrap_or_default();
    let child = unsafe {
        // (the parent's own drawing kept off the view: it paints all of its client area)
        let style = GetWindowLongPtrW(parent, GWL_STYLE);
        SetWindowLongPtrW(parent, GWL_STYLE, style | WS_CLIPCHILDREN.0 as isize);
        CreateWindowExW(
            WS_EX_NOPARENTNOTIFY,
            CLASS,
            w!(""),
            WS_CHILD | WS_CLIPSIBLINGS,
            0, 0, 1, 1,
            parent,
            None,
            hinst,
            None,
        )
    };
    let Ok(child) = child else {
        crate::log("couldn't make the view's window");
        return false;
    };
    unsafe {
        let _ = SetWindowSubclass(parent, Some(parent_proc), SUBCLASS_ID, 0);
    }
    with(|s| {
        s.parent = parent;
        s.child = child;
        s.surface = None;
    });
    cover(parent, child);
    true
}

/// the view's window over all of the parent's inside, shown
fn cover(parent: HWND, child: HWND) {
    unsafe {
        let mut r = RECT::default();
        let _ = GetClientRect(parent, &mut r);
        let _ = SetWindowPos(child, HWND_TOP, 0, 0, r.right.max(1), r.bottom.max(1), SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = InvalidateRect(child, None, false);
    }
}

/// the view's window's inside (its swap chain's size)
fn client_size(h: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(h, &mut r);
    }
    (r.right - r.left, r.bottom - r.top)
}

pub fn detach() {
    let (parent, child) = with(|s| {
        let pc = (s.parent, s.child);
        s.parent = HWND::default();
        s.child = HWND::default();
        s.surface = None;
        s.pan = None;
        pc
    })
    .unwrap_or_default();
    unsafe {
        if !parent.0.is_null() && IsWindow(parent).as_bool() {
            let _ = RemoveWindowSubclass(parent, Some(parent_proc), SUBCLASS_ID);
        }
        if !child.0.is_null() && IsWindow(child).as_bool() {
            let _ = DestroyWindow(child);
        }
    }
}

fn invalidate(child: HWND) {
    if !child.0.is_null() {
        unsafe {
            let _ = InvalidateRect(child, None, false);
        }
    }
}

/// The score's place in the window (0 wide or high: no score)
pub fn set_rect(x: i32, y: i32, w: i32, h: i32) {
    let child = with(|s| {
        if s.rect == (x, y, w, h) {
            return HWND::default();
        }
        s.rect = (x, y, w, h);
        clamp(s);
        s.child
    });
    invalidate(child.unwrap_or_default());
}

fn clamp(s: &mut State) {
    let before = s.view;
    let (_, _, w, h) = s.rect;
    if s.scene.count > 0 && w > 0 && h > 0 {
        geometry::clamp(&s.scene, &mut s.view, w as f64, h as f64);
    }
    if s.view != before {
        s.changed = true;
    }
}

pub fn set_scene(text: &str) {
    let child = with(|s| {
        if s.scene_text == text {
            return HWND::default();
        }
        s.scene_text = text.to_string();
        s.scene = format::parse_scene(text);
        if let Some(sf) = s.surface.as_mut() {
            sf.cache.decor.clear();
        }
        // (lines no page has any more: let go, but for the last few hundred)
        if s.lines.len() > 600 {
            let keep: std::collections::HashSet<i32> = s.scene.lines.iter().map(|l| l.id).collect();
            s.lines.retain(|id, _| keep.contains(id));
            s.line_texts.retain(|id, _| keep.contains(id));
            if let Some(sf) = s.surface.as_mut() {
                sf.cache.lists.retain(|id, _| keep.contains(id));
            }
        }
        clamp(s);
        s.child
    });
    invalidate(child.unwrap_or_default());
}

pub fn set_line(id: i32, text: &str) {
    let child = with(|s| {
        s.lines.insert(id, Line::parse(text));
        s.line_texts.insert(id, text.to_string());
        if let Some(sf) = s.surface.as_mut() {
            sf.cache.lists.remove(&id);
        }
        s.child
    });
    invalidate(child.unwrap_or_default());
}

/// whether there's a view (made at the first attach)
pub fn ready() -> bool {
    with(|_| ()).is_some()
}

pub fn has_line(id: i32) -> bool {
    with(|s| s.lines.contains_key(&id)).unwrap_or(false)
}

/// What the view draws now (its scene, the lines placed on it, the overlay, the scroll and zoom, its
/// size), written to `path` as offscreen::parse_dump reads it (examples/render draws it into a PNG).
pub fn dump(path: &str) -> bool {
    let text = with(|s| {
        let mut out = format!("@scene\n{}\n", s.scene_text);
        for pl in &s.scene.lines {
            if let Some(t) = s.line_texts.get(&pl.id) {
                out += &format!("@line {}\n{}\n", pl.id, t);
            }
        }
        out += &format!("@overlay\n{}\n", s.overlay_text);
        let (x, y, w, h) = s.rect;
        out += &format!("@view {} {} {} {} {}\n", s.view.scroll_x, s.view.scroll_y, s.view.sp, w, h);
        let (fw, fh) = client_size(s.child);
        out += &format!("@window {x} {y} {fw} {fh}\n");
        out
    });
    match text {
        Some(t) => std::fs::write(path, t).is_ok(),
        None => false,
    }
}

pub fn set_overlay(text: &str) {
    let child = with(|s| {
        if s.overlay_text == text {
            return HWND::default();
        }
        s.overlay_text = text.to_string();
        s.overlay = format::parse_overlay(text);
        s.child
    });
    invalidate(child.unwrap_or_default());
}

pub fn set_view(x: f64, y: f64, sp: f64) {
    let child = with(|s| {
        let v = View { scroll_x: x, scroll_y: y, sp: if sp > 0.0 { sp } else { s.view.sp } };
        if v == s.view {
            return HWND::default();
        }
        s.view = v;
        s.changed = false;
        s.child
    });
    invalidate(child.unwrap_or_default());
}

pub fn get_view() -> (f64, f64, f64, bool) {
    with(|s| {
        let ch = s.changed;
        s.changed = false;
        (s.view.scroll_x, s.view.scroll_y, s.view.sp, ch)
    })
    .unwrap_or((0.0, 0.0, 0.0, false))
}

/// frames drawn, and frames that failed in a row (examples/host's check)
pub fn stats() -> (u64, u32) {
    with(|s| (s.painted, s.failures)).unwrap_or((0, 0))
}

// ---- input taken from the script's window ----

fn lo(l: LPARAM) -> i32 {
    (l.0 & 0xFFFF) as i16 as i32
}
fn hi(l: LPARAM) -> i32 {
    ((l.0 >> 16) & 0xFFFF) as i16 as i32
}
fn key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(vk.0 as i32) < 0 }
}

/// (x, y) in the parent's client area inside the view: the point in the view
fn in_view(s: &State, x: i32, y: i32) -> Option<(f64, f64)> {
    let (rx, ry, rw, rh) = s.rect;
    (s.scene.count > 0 && rw > 0 && x >= rx && x < rx + rw && y >= ry && y < ry + rh).then(|| ((x - rx) as f64, (y - ry) as f64))
}

unsafe extern "system" fn parent_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    let handled = std::panic::catch_unwind(|| on_parent(hwnd, msg, wp, lp)).unwrap_or(None);
    if let Some((r, child)) = handled {
        if !child.0.is_null() {
            let _ = InvalidateRect(child, None, false);
            let _ = UpdateWindow(child);   // (drawn now, not at the script's next frame)
        }
        return r;
    }
    if msg == WM_SIZE {
        // (resized: the view still covers it, at once)
        if let Some(child) = with(|s| (s.parent == hwnd).then_some(s.child)).flatten() {
            cover(hwnd, child);
        }
    }
    if msg == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(parent_proc), SUBCLASS_ID);
        with(|s| {
            if s.parent == hwnd {
                s.parent = HWND::default();
                s.child = HWND::default();
                s.surface = None;
            }
        });
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

/// Some((result, the view's window to draw again)) when the message is the view's
fn on_parent(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<(LRESULT, HWND)> {
    with(|s| {
        let (_, _, vw, vh) = s.rect;
        let (vw, vh) = (vw as f64, vh as f64);
        match msg {
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let mut p = POINT { x: lo(lp), y: hi(lp) };
                unsafe {
                    let _ = ScreenToClient(hwnd, &mut p);
                }
                let (mx, my) = in_view(s, p.x, p.y)?;
                if s.locked {
                    return Some((LRESULT(0), HWND::default()));
                }
                let steps = ((wp.0 >> 16) & 0xFFFF) as i16 as f64 / 120.0;
                if msg == WM_MOUSEWHEEL {
                    geometry::wheel(&s.scene, &mut s.view, steps, key_down(VK_CONTROL), key_down(VK_SHIFT), mx, my, vw, vh);
                } else {
                    geometry::hwheel(&s.scene, &mut s.view, steps, vw, vh);
                }
                s.changed = true;
                Some((LRESULT(0), s.child))
            }
            WM_MBUTTONDOWN | WM_LBUTTONDOWN => {
                if msg == WM_LBUTTONDOWN && !key_down(VK_MENU) {
                    return None;
                }
                in_view(s, lo(lp), hi(lp))?;
                if s.locked {
                    return Some((LRESULT(0), HWND::default()));
                }
                s.pan = Some(Pan { x: lo(lp), y: hi(lp), sx: s.view.scroll_x, sy: s.view.scroll_y });
                unsafe {
                    SetCapture(hwnd);
                }
                Some((LRESULT(0), HWND::default()))
            }
            WM_MOUSEMOVE => {
                let p = s.pan.as_ref()?;
                s.view.scroll_x = p.sx - (lo(lp) - p.x) as f64;
                s.view.scroll_y = p.sy - (hi(lp) - p.y) as f64;
                geometry::clamp(&s.scene, &mut s.view, vw, vh);
                s.changed = true;
                Some((LRESULT(0), s.child))
            }
            WM_MBUTTONUP | WM_LBUTTONUP => {
                s.pan.take()?;
                unsafe {
                    let _ = ReleaseCapture();
                }
                Some((LRESULT(0), HWND::default()))
            }
            WM_CAPTURECHANGED => {
                s.pan = None;
                None
            }
            _ => None,
        }
    })
    .flatten()
}

// ---- drawing ----

unsafe extern "system" fn child_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(hwnd, &mut ps);
            let _ = std::panic::catch_unwind(|| {
                with(|s| {
                    match paint(s) {
                        Ok(()) => {
                            s.failures = 0;
                            s.painted += 1;
                        }
                        Err(e) => {
                            s.surface = None;   // (made again at the next frame: a lost device...)
                            s.failures += 1;
                            if s.failures == 1 {
                                crate::log(&format!("drawing failed: {e}"));
                            } else if s.failures == 3 {
                                crate::log("drawing failed again: the Score Editor draws its pages itself");
                            }
                        }
                    }
                })
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn make_surface(f: &Factories, hwnd: HWND, w: u32, h: u32) -> Result<Surface> {
    unsafe {
        // (the graphics card; else Windows' own software device: a remote desktop, no driver)
        let make = |kind: D3D_DRIVER_TYPE| -> Result<ID3D11Device> {
            let mut device = None;
            D3D11CreateDevice(
                None,
                kind,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            device.ok_or_else(|| windows::core::Error::from(E_FAIL))
        };
        let device = make(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| make(D3D_DRIVER_TYPE_WARP))?;
        let dxgi: IDXGIDevice = device.cast()?;
        let d2d_device = f.d2d.CreateDevice(&dxgi)?;
        let ctx = d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let adapter = dxgi.GetAdapter()?;
        let factory: IDXGIFactory2 = adapter.GetParent()?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w,
            Height: h,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            ..Default::default()
        };
        let swap = factory.CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)?;
        let mut sf = Surface { ctx, swap, target: None, size: (w, h), cache: Cache::default() };
        bind_target(&mut sf)?;
        Ok(sf)
    }
}

fn bind_target(sf: &mut Surface) -> Result<()> {
    unsafe {
        let surface: IDXGISurface = sf.swap.GetBuffer(0)?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        let bmp = sf.ctx.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
        sf.ctx.SetTarget(&bmp);
        sf.ctx.SetDpi(96.0, 96.0);
        sf.ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        sf.target = Some(bmp);
    }
    Ok(())
}

fn resize(sf: &mut Surface, w: u32, h: u32) -> Result<()> {
    unsafe {
        sf.ctx.SetTarget(None);
        sf.target = None;
        sf.swap.ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
    }
    sf.size = (w, h);
    bind_target(sf)
}

fn paint(s: &mut State) -> Result<()> {
    if s.child.0.is_null() {
        return Ok(());
    }
    // (the frame: the window, the score in its place)
    let (rx, ry, rw, rh) = s.rect;
    let (w, h) = client_size(s.child);
    if w <= 0 || h <= 0 {
        return Ok(());
    }
    let area = frame::Area { x: rx as f64, y: ry as f64, w: rw.max(0) as f64, h: rh.max(0) as f64, fw: w as f64, fh: h as f64 };
    if s.factories.is_none() {
        let f = Factories::new()?;
        s.fonts = Some(Fonts::new(&f.dwrite)?);
        s.factories = Some(f);
    }
    let (w, h) = (w as u32, h as u32);
    if s.surface.is_none() {
        s.surface = Some(make_surface(s.factories.as_ref().unwrap(), s.child, w, h)?);
    }
    // moved by hand (a drag held, the wheel since the script last took the view): shown without
    // waiting for the screen's refresh. Waiting, each mouse move's frame kept REAPER's message queue
    // busy, its timer (the script's frames) never came: the play cursor stood still while panning.
    let by_hand = s.pan.is_some() || s.changed;
    let State { scene, view, lines, overlay, surface, factories, fonts, .. } = s;
    let sf = surface.as_mut().unwrap();
    if sf.size != (w, h) {
        resize(sf, w, h)?;
    }
    frame::draw(&sf.ctx, factories.as_ref().unwrap(), fonts.as_mut().unwrap(), &mut sf.cache, scene, view, lines, overlay, area)?;
    unsafe { sf.swap.Present(if by_hand { 0 } else { 1 }, DXGI_PRESENT(0)).ok() }
}
