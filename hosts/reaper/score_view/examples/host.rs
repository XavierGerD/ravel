//! cargo run --release --example host -- <dump>: the view in a window of its own, as it is in the
//! Score Editor's (a window titled "Score Editor", off the screen): attached, given what the dump
//! holds (see src/offscreen.rs), drawn; the wheel, Ctrl+wheel, a middle drag and an Alt drag sent
//! to that window move the view as the page view's rules say; a click and the wheel over the
//! toolbar go on to the window. Exits 1 with what failed.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use score_scene::geometry::{self, View};
use score_scene::format;
use reaper_score_view::{offscreen, window};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const W: i32 = 900;
const H: i32 = 600;
const TOP: i32 = 30;   // (the toolbar: the score under it)

static CLICKS: AtomicU32 = AtomicU32::new(0);
static WHEELS: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            CLICKS.fetch_add(1, Ordering::SeqCst);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            WHEELS.fetch_add(1, Ordering::SeqCst);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn pump(ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    unsafe {
        let mut m = MSG::default();
        while Instant::now() < end {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

fn keys(ctrl: bool, alt: bool) {
    unsafe {
        let mut k = [0u8; 256];
        let _ = GetKeyboardState(&mut k);
        k[VK_CONTROL.0 as usize] = if ctrl { 0x80 } else { 0 };
        k[VK_MENU.0 as usize] = if alt { 0x80 } else { 0 };
        let _ = SetKeyboardState(&k);
    }
}

fn lp(x: i32, y: i32) -> LPARAM {
    LPARAM(((y as u16 as u32) << 16 | x as u16 as u32) as isize)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(path) = args.get(1) else {
        eprintln!("usage: host <dump>");
        std::process::exit(2);
    };
    let d = offscreen::parse_dump(&std::fs::read_to_string(path).expect("couldn't read the dump"));
    let mut fails = Vec::new();
    let mut check = |label: &str, ok: bool, detail: String| {
        println!("{} {label}  ({detail})", if ok { "PASS" } else { "FAIL" });
        if !ok {
            fails.push(label.to_string());
        }
    };
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        let wc = WNDCLASSW { lpfnWndProc: Some(host_proc), hInstance: hinst, lpszClassName: w!("ScoreViewTestHost"), ..Default::default() };
        RegisterClassW(&wc);
        let mut r = RECT { left: 0, top: 0, right: W, bottom: H };
        let _ = AdjustWindowRectEx(&mut r, WS_POPUP, false, WS_EX_TOOLWINDOW);
        let host = CreateWindowExW(WS_EX_TOOLWINDOW, w!("ScoreViewTestHost"), w!("Score Editor"), WS_POPUP | WS_VISIBLE,
                                   -6000, -6000, r.right - r.left, r.bottom - r.top, None, None, hinst, None)
            .expect("no window");
        window::init(hinst);

        check("attached to a window", window::attach_to(host), String::new());
        check("attached again: the same view", window::attach_to(host), String::new());

        window::set_rect(0, TOP, W, H - TOP);
        window::set_scene(&d.scene);
        for (id, t) in &d.lines {
            window::set_line(*id, t);
        }
        window::set_overlay(&d.overlay);
        window::set_view(0.0, 0.0, d.view.sp);
        pump(300);
        let (painted, failures) = window::stats();
        check("drawn (the GPU's swap chain, its lines' command lists)", painted >= 1 && failures == 0, format!("{painted} frames, {failures} failed"));
        let (_, _, _, changed) = window::get_view();
        check("its view as the script set it (not moved by it)", !changed, String::new());

        let sc = format::parse_scene(&d.scene);
        let (vw, vh) = (W as f64, (H - TOP) as f64);
        let screen = |x: i32, y: i32| {
            let mut p = POINT { x, y };
            let _ = windows::Win32::Graphics::Gdi::ClientToScreen(host, &mut p);
            p
        };
        // the wheel over the view: down the page
        let p = screen(400, 300);
        keys(false, false);
        let _ = PostMessageW(host, WM_MOUSEWHEEL, WPARAM(((-120i16 as u16 as usize) << 16) as usize), lp(p.x, p.y));
        pump(100);
        let mut want = View { scroll_x: 0.0, scroll_y: 0.0, sp: d.view.sp };
        geometry::wheel(&sc, &mut want, -1.0, false, false, 400.0, (300 - TOP) as f64, vw, vh);
        let (x, y, sp, changed) = window::get_view();
        check("the wheel over it: the view scrolled (the page view's rules), for the script to take on",
              changed && (x, y, sp) == (want.scroll_x, want.scroll_y, want.sp) && WHEELS.load(Ordering::SeqCst) == 0,
              format!("{:?} want {:?}", (x, y, sp), want));
        // Ctrl+wheel: zoom about the mouse
        keys(true, false);
        let _ = PostMessageW(host, WM_MOUSEWHEEL, WPARAM((120usize) << 16), lp(p.x, p.y));
        pump(100);
        keys(false, false);
        geometry::wheel(&sc, &mut want, 1.0, true, false, 400.0, (300 - TOP) as f64, vw, vh);
        let (x, y, sp, changed) = window::get_view();
        check("Ctrl+wheel: zoomed about the mouse", changed && (x, y, sp) == (want.scroll_x, want.scroll_y, want.sp),
              format!("{:?} want {:?}", (x, y, sp), want));
        // a middle drag, an Alt drag: panned
        let _ = PostMessageW(host, WM_MBUTTONDOWN, WPARAM(0), lp(400, 300));
        let _ = PostMessageW(host, WM_MOUSEMOVE, WPARAM(0), lp(360, 250));
        let _ = PostMessageW(host, WM_MBUTTONUP, WPARAM(0), lp(360, 250));
        pump(100);
        let mut panned = View { scroll_x: want.scroll_x + 40.0, scroll_y: want.scroll_y + 50.0, sp: want.sp };
        geometry::clamp(&sc, &mut panned, vw, vh);
        let (x, y, _, changed) = window::get_view();
        check("a middle drag: panned", changed && (x, y) == (panned.scroll_x, panned.scroll_y),
              format!("{:?} want {:?}", (x, y), (panned.scroll_x, panned.scroll_y)));
        keys(false, true);
        let _ = PostMessageW(host, WM_LBUTTONDOWN, WPARAM(0), lp(400, 300));
        let _ = PostMessageW(host, WM_MOUSEMOVE, WPARAM(0), lp(430, 320));
        let _ = PostMessageW(host, WM_LBUTTONUP, WPARAM(0), lp(430, 320));
        pump(100);
        keys(false, false);
        let mut alt = View { scroll_x: panned.scroll_x - 30.0, scroll_y: panned.scroll_y - 20.0, sp: want.sp };
        geometry::clamp(&sc, &mut alt, vw, vh);
        let (x, y, _, _) = window::get_view();
        check("an Alt drag: panned, the click not the window's", (x, y) == (alt.scroll_x, alt.scroll_y) && CLICKS.load(Ordering::SeqCst) == 0,
              format!("{:?} want {:?}, clicks {}", (x, y), (alt.scroll_x, alt.scroll_y), CLICKS.load(Ordering::SeqCst)));
        // a drag's frames shown without waiting for the screen's refresh: waiting, each mouse move's
        // frame kept the message queue busy, and REAPER's timer (the script's frames: the play cursor)
        // never came while panning. 20 moves, each painted: well under 20 refreshes.
        let _ = SendMessageW(host, WM_MBUTTONDOWN, WPARAM(0), lp(400, 300));
        let t0 = Instant::now();
        let mut shown = 0;
        for i in 0..20 {
            let (before, _) = window::stats();
            let _ = SendMessageW(host, WM_MOUSEMOVE, WPARAM(0), lp(400 - 2 * i, 300));
            let end = Instant::now() + Duration::from_millis(200);
            let mut m = MSG::default();
            while window::stats().0 == before && Instant::now() < end {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            if window::stats().0 > before { shown += 1 }
        }
        let took = t0.elapsed().as_millis();
        let _ = SendMessageW(host, WM_MBUTTONUP, WPARAM(0), lp(360, 300));
        window::set_view(x, y, want.sp);               // (back where the Alt drag left it)
        let _ = window::get_view();
        check("a drag's 20 moves each shown without waiting for the screen's refresh (the script's frames go on)",
              shown == 20 && took < 160, format!("{shown} shown in {took} ms"));
        // what isn't the view's goes on to the window
        let _ = PostMessageW(host, WM_LBUTTONDOWN, WPARAM(0), lp(400, 300));
        let _ = PostMessageW(host, WM_LBUTTONUP, WPARAM(0), lp(400, 300));
        let t = screen(400, 10);
        let _ = PostMessageW(host, WM_MOUSEWHEEL, WPARAM(((-120i16 as u16 as usize) << 16) as usize), lp(t.x, t.y));
        pump(100);
        let (x2, y2, _, changed) = window::get_view();
        check("a click, the wheel over the toolbar: the window's (the view stays)",
              CLICKS.load(Ordering::SeqCst) == 1 && WHEELS.load(Ordering::SeqCst) == 1 && !changed && (x2, y2) == (x, y),
              format!("clicks {}, wheels {}", CLICKS.load(Ordering::SeqCst), WHEELS.load(Ordering::SeqCst)));
        // the view transparent to the mouse: clicks, hovering reach the window under it
        let child = FindWindowExW(host, None, w!("ScoreEditorScoreView"), None).unwrap_or_default();
        let hit = SendMessageW(child, WM_NCHITTEST, WPARAM(0), lp(p.x, p.y));
        check("the view's window: transparent to the mouse", !child.0.is_null() && hit.0 == HTTRANSPARENT as isize,
              format!("{:?}", hit.0));
        // the script's own scroll and zoom; then a frame more drawn
        window::set_view(10.0, 20.0, d.view.sp * 1.5);
        pump(100);
        let (x, y, sp, changed) = window::get_view();
        let (painted2, failures) = window::stats();
        check("the script's view set: as it is, drawn again", (x, y, sp) == (10.0, 20.0, d.view.sp * 1.5) && !changed
              && painted2 > painted && failures == 0, format!("{:?}, {painted2} frames", (x, y, sp)));
        // the window covered whatever the score's place, its size too as it changes
        let covers = || { let (mut a, mut b) = (RECT::default(), RECT::default()); let _ = GetClientRect(host, &mut a); let _ = GetClientRect(child, &mut b); a == b && IsWindowVisible(child).as_bool() };
        let whole = covers();
        window::set_rect(0, 0, 0, 0);
        pump(60);
        let none = covers();
        let _ = SetWindowPos(host, None, 0, 0, 700, 500, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        pump(60);
        let resized = covers();
        let (_, failures) = window::stats();
        window::detach();
        let gone = !IsWindow(child).as_bool();
        check("the window covered: with a score, without one, resized; then the view taken away", whole && none && resized && failures == 0 && gone,
              format!("{whole} {none} {resized} {failures} {gone}"));
        let _ = DestroyWindow(host);
    }
    if !fails.is_empty() {
        std::process::exit(1);
    }
}
