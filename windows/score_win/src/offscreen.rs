//! A frame drawn into a bitmap and saved as a PNG: what the view shows for what the Lua sent, for a
//! test (examples/render.rs; the Lua tests' fake view writes the dump). Drawn on the CPU (a WIC
//! bitmap), or with SCORE_VIEW_HW=1 on the graphics card as the window draws (read back).
//!
//! The dump: sections, each from a line starting with @ to the next:
//! `@scene`, `@line id`, `@overlay` (their text as sent), `@view scroll_x scroll_y sp w h` (w x h:
//! the score's size), and `@window x y fw fh` (the score at x, y in a frame of fw x fh: the window;
//! without it, the score alone).

use std::collections::HashMap;

use windows::core::{Interface, Result, HSTRING};
use windows::Win32::Foundation::{GENERIC_WRITE, HMODULE};
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

use score_scene::format::{parse_overlay, parse_scene};
use crate::frame::{self, Area, Cache, Line};
use score_scene::geometry::View;
use crate::render::{Factories, Fonts};

#[derive(Default)]
pub struct Dump {
    pub scene: String,
    pub lines: Vec<(i32, String)>,
    pub overlay: String,
    pub view: View,
    /// the frame's size
    pub size: (u32, u32),
    /// where the score is in it
    pub area: Area,
}

pub fn parse_dump(text: &str) -> Dump {
    let mut d = Dump { size: (800, 600), area: Area::whole(800.0, 600.0), ..Default::default() };
    let mut window: Option<Vec<f64>> = None;
    enum At {
        None,
        Scene,
        Line,
        Overlay,
    }
    let mut at = At::None;
    for line in text.lines() {
        if let Some(head) = line.strip_prefix('@') {
            let mut it = head.split_ascii_whitespace();
            at = match it.next() {
                Some("scene") => At::Scene,
                Some("line") => {
                    d.lines.push((it.next().and_then(|v| v.parse().ok()).unwrap_or(0), String::new()));
                    At::Line
                }
                Some("overlay") => At::Overlay,
                Some("view") => {
                    let v: Vec<f64> = it.filter_map(|v| v.parse().ok()).collect();
                    if v.len() >= 5 {
                        d.view = View { scroll_x: v[0], scroll_y: v[1], sp: v[2] };
                        d.size = (v[3] as u32, v[4] as u32);
                        d.area = Area::whole(v[3], v[4]);
                    }
                    At::None
                }
                Some("window") => {
                    window = Some(it.filter_map(|v| v.parse().ok()).collect());
                    At::None
                }
                _ => At::None,
            };
            continue;
        }
        let into = match at {
            At::Scene => &mut d.scene,
            At::Line => &mut d.lines.last_mut().unwrap().1,
            At::Overlay => &mut d.overlay,
            At::None => continue,
        };
        into.push_str(line);
        into.push('\n');
    }
    if let Some(v) = window.filter(|v| v.len() >= 4) {
        d.area = Area { x: v[0], y: v[1], w: d.area.w, h: d.area.h, fw: v[2], fh: v[3] };
        d.size = (v[2] as u32, v[3] as u32);
    }
    d
}

/// The dump's frame drawn on the graphics card (a hardware device's context, as the window's),
/// its pixels read back (BGRA, w * 4 a row).
unsafe fn draw_hw(d: &Dump, f: &Factories) -> Result<Vec<u8>> {
    let (w, h) = d.size;
    let mut device = None;
    D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                      Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut device), None, None)?;
    let device = device.unwrap();
    let dxgi: IDXGIDevice = device.cast()?;
    let ctx = f.d2d.CreateDevice(&dxgi)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
    let props = |options| D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: options,
        colorContext: std::mem::ManuallyDrop::new(None),
    };
    let size = D2D_SIZE_U { width: w, height: h };
    let target = ctx.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW))?;
    ctx.SetTarget(&target);
    ctx.SetDpi(96.0, 96.0);
    ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    let mut fonts = Fonts::new(&f.dwrite)?;
    let mut cache = Cache::default();
    let lines: HashMap<i32, Line> = d.lines.iter().map(|(id, t)| (*id, Line::parse(t))).collect();
    frame::draw(&ctx, f, &mut fonts, &mut cache, &parse_scene(&d.scene), &d.view, &lines, &parse_overlay(&d.overlay), d.area)?;
    let back = ctx.CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW))?;
    back.CopyFromBitmap(None, &target, None)?;
    let m = back.Map(D2D1_MAP_OPTIONS_READ)?;
    let mut px = vec![0u8; (w * h * 4) as usize];
    for y in 0..h as usize {
        let row = std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), (w * 4) as usize);
        px[y * (w * 4) as usize..(y + 1) * (w * 4) as usize].copy_from_slice(row);
    }
    back.Unmap()?;
    Ok(px)
}

/// The dump's frame, saved as a PNG at `path`.
pub fn render_png(d: &Dump, path: &str) -> Result<()> {
    let (w, h) = d.size;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let f = Factories::new()?;
        if std::env::var("SCORE_VIEW_HW").as_deref() == Ok("1") {
            let px = draw_hw(d, &f)?;
            let bmp = wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGRA, w * 4, &px)?;
            return save_png(&wic, &bmp, w, h, path);
        }
        let bmp = wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let rt = f.d2d.CreateWicBitmapRenderTarget(&bmp, &props)?;
        let ctx: ID2D1DeviceContext = rt.cast()?;
        ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let mut fonts = Fonts::new(&f.dwrite)?;
        let mut cache = Cache::default();
        let scene = parse_scene(&d.scene);
        let lines: HashMap<i32, Line> = d.lines.iter().map(|(id, t)| (*id, Line::parse(t))).collect();
        let overlay = parse_overlay(&d.overlay);
        frame::draw(&ctx, &f, &mut fonts, &mut cache, &scene, &d.view, &lines, &overlay, d.area)?;
        save_png(&wic, &bmp, w, h, path)
    }
}

fn save_png(wic: &IWICImagingFactory, bmp: &IWICBitmap, w: u32, h: u32, path: &str) -> Result<()> {
    unsafe {
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0)?;
        let enc = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut fr = None;
        enc.CreateNewFrame(&mut fr, std::ptr::null_mut())?;
        let fr = fr.unwrap();
        fr.Initialize(None)?;
        fr.SetSize(w, h)?;
        let mut fmt = GUID_WICPixelFormat32bppPBGRA;
        fr.SetPixelFormat(&mut fmt)?;
        fr.WriteSource(bmp, std::ptr::null())?;
        fr.Commit()?;
        enc.Commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dump_sections() {
        let d = parse_dump("@scene\nG 1 595 842 24 20 5 1.5 30\nI 1 50 60 3\n@line 3\nR 0 0 10 1\nL 0 0 1 1 0.2\n@overlay\nW\nR 0 0 5 5\n@view 10 20 8 640 480\n");
        assert_eq!(d.scene, "G 1 595 842 24 20 5 1.5 30\nI 1 50 60 3\n");
        assert_eq!(d.lines, vec![(3, "R 0 0 10 1\nL 0 0 1 1 0.2\n".to_string())]);
        assert_eq!(d.overlay, "W\nR 0 0 5 5\n");
        assert_eq!(d.view, View { scroll_x: 10.0, scroll_y: 20.0, sp: 8.0 });
        assert_eq!(d.size, (640, 480));
        assert_eq!(d.area, Area::whole(640.0, 480.0));
        // (the score in its place, the frame the window)
        let d = parse_dump("@overlay\nW\nR 0 0 900 90\n@view 0 0 8 820 410\n@window 80 90 900 500\n");
        assert_eq!(d.size, (900, 500));
        assert_eq!(d.area, Area { x: 80.0, y: 90.0, w: 820.0, h: 410.0, fw: 900.0, fh: 500.0 });
    }
}
