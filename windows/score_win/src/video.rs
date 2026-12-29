//! Video export on Windows (REAPER's extension: ScoreEditor_VideoStart / _Progress / _Cancel / _Error, as
//! macos/score_mac/appkit/score_export.m's score_mac_video_* on macOS): a film (core/score_core/src/video.rs's
//! Film text) over the pages' drawing list (export.rs's list) encoded with its sound (a WAV REAPER rendered) as an
//! .mp4, one at a time, on a thread of its own.
//!
//! Each shot's page is drawn once with Direct2D (render.rs's drawing, onto a WIC bitmap) and made NV12; each frame
//! is a copy of it with the cursor blended over it (only the cursor's own pixels made NV12 again). Media
//! Foundation's sink writer encodes them as H.264 (High, 40 Mbit/s, a key frame a second: YouTube's for 4K at 30),
//! the graphics card's encoder when there is one, and the sound as AAC at 192 kbit/s (Windows's AAC encoder tops
//! out there). A cancelled or failed video leaves no file.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread::JoinHandle;

use windows::core::HSTRING;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;

use score_scene::format::{parse_op, Op};

use crate::render::{draw_ops, Brushes, Factories, Fonts};

// ---- what it's given ----

/// a stretch of frames' picture: a drawing of the list (1-based: a page, or after the pages a line alone) placed in
/// the frame (a page's mm to pixels: x · scale + dx, y down), drawn on white within `clip` (pixels: x, y, w, h),
/// `around` filling the rest
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shot { page: usize, scale: f64, dx: f64, dy: f64, clip: [f64; 4], around: [f64; 3] }

/// a frame: its shot (0-based), the cursor (pixels: x, top, bottom; none: hidden)
#[derive(Clone, Copy, Debug, PartialEq)]
struct Frame { shot: usize, cursor: Option<(f64, f64, f64)> }

/// every frame of a video, as the Film text has it
#[derive(Clone, Debug, PartialEq)]
struct Film { w: u32, h: u32, fps: u32, cursor: [f64; 4], cursor_px: f64, shots: Vec<Shot>, frames: Vec<Frame> }

/// the Film text read (video.rs's Film::text): None when it has no picture to make, or a frame's shot isn't there
fn film(text: &str) -> Option<Film> {
    let mut f = Film { w: 0, h: 0, fps: 0, cursor: [0.57, 0.52, 0.85, 0.95], cursor_px: 6.0, shots: vec![], frames: vec![] };
    for line in text.lines() {
        let mut it = line.split_ascii_whitespace();
        let tag = it.next();
        let v: Vec<f64> = it.filter_map(|t| t.parse().ok()).collect();
        match tag {
            Some("V") if v.len() >= 3 => (f.w, f.h, f.fps) = (v[0] as u32, v[1] as u32, v[2] as u32),
            Some("C") if v.len() >= 5 => (f.cursor, f.cursor_px) = ([v[0], v[1], v[2], v[3]], v[4]),
            Some("S") if v.len() >= 11 => f.shots.push(Shot { page: v[0] as usize, scale: v[1], dx: v[2], dy: v[3], clip: [v[4], v[5], v[6], v[7]],
                                                                around: [v[8], v[9], v[10]] }),
            Some("F") if !v.is_empty() => f.frames.push(Frame { shot: v[0] as usize, cursor: (v.len() >= 4).then(|| (v[1], v[2], v[3])) }),
            _ => {}
        }
    }
    // (NV12: two by two pixels share their colour, so the picture's sides are even)
    let even = f.w > 0 && f.h > 0 && f.w.is_multiple_of(2) && f.h.is_multiple_of(2);
    (even && f.fps > 0 && !f.shots.is_empty() && !f.frames.is_empty() && f.frames.iter().all(|fr| fr.shot < f.shots.len())).then_some(f)
}

/// the drawing list read (export.rs's list): each page's drawing, in points. Its music text ("T Leland ...", a
/// glyph written as text: export.rs's glyphs_as_text) is put back on its baseline at its em, by the metrics it was
/// written with, as macOS's CoreText draws it
fn pages(text: &str) -> Vec<Vec<Op>> {
    let mut out: Vec<Vec<Op>> = vec![];
    for line in text.lines() {
        if line.starts_with("P ") { out.push(vec![]); continue }
        let (Some(page), Some(op)) = (out.last_mut(), parse_op(line)) else { continue };
        page.push(match op {
            Op::Text { face, size, bold, italic, x, y, s } if face == "Leland" || face == "Leland Text" => {
                let (a, d) = score_core::export::metrics(&face);
                let em = size as f64 / (a + d);
                Op::Glyph { face, em: em as f32, bold, italic, x, y: (y as f64 + em * a) as f32, s }
            }
            op => op,
        });
    }
    out
}

/// a WAV's sound: its rate, channels and samples (16, 24 or 32-bit integers, or 32-bit floats), where its data is
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wav { rate: u32, channels: u16, bits: u16, float: bool, offset: u64, len: u64 }

impl Wav {
    fn frame_bytes(&self) -> u64 { self.channels as u64 * (self.bits / 8) as u64 }
}

/// a WAV's header read (its data left where it is), or why it can't be encoded
fn wav(path: &Path) -> Result<Wav, String> {
    let mut f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut head = [0u8; 12];
    f.read_exact(&mut head).map_err(|_| "the sound isn't a WAV".to_string())?;
    if &head[0..4] != b"RIFF" || &head[8..12] != b"WAVE" { return Err("the sound isn't a WAV".into()) }
    let u16le = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32le = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut fmt: Option<(u16, u16, u32, u16)> = None;
    let mut pos = 12u64;
    loop {
        let mut ch = [0u8; 8];
        if f.read_exact(&mut ch).is_err() { return Err("the sound has no samples".into()) }
        let n = u32le(&ch, 4) as u64;
        pos += 8;
        match &ch[0..4] {
            b"fmt " => {
                let mut b = vec![0u8; n.min(64) as usize];
                f.read_exact(&mut b).map_err(|_| "the sound's format can't be read".to_string())?;
                if b.len() < 16 { return Err("the sound's format can't be read".into()) }
                // (WAVE_FORMAT_EXTENSIBLE: its sub-format's first two bytes are the format's)
                let tag = if u16le(&b, 0) == 0xFFFE && b.len() >= 26 { u16le(&b, 24) } else { u16le(&b, 0) };
                fmt = Some((tag, u16le(&b, 2), u32le(&b, 4), u16le(&b, 14)));
            }
            b"data" => {
                let (tag, channels, rate, bits) = fmt.ok_or("the sound's format isn't given before its samples")?;
                // (a size the file can't hold: what's there, as a render cut short has it)
                let len = if pos + n > size { size.saturating_sub(pos) } else { n };
                let w = Wav { rate, channels, bits, float: tag == 3, offset: pos, len };
                let ok = match tag { 1 => matches!(bits, 16 | 24 | 32), 3 => bits == 32, _ => false };
                if !ok { return Err(format!("the sound's samples can't be encoded (format {tag}, {bits}-bit)")) }
                if !(1..=2).contains(&channels) { return Err(format!("the sound has {channels} channels (1 or 2 can be encoded)")) }
                if rate != 44100 && rate != 48000 { return Err(format!("the sound is at {rate} Hz (44.1 or 48 kHz can be encoded)")) }
                return Ok(w);
            }
            _ => {}
        }
        // (a chunk's size is padded to an even count)
        pos = (pos + n + (n & 1)).min(size);
        if f.seek(SeekFrom::Start(pos)).is_err() || pos >= size { return Err("the sound has no samples".into()) }
    }
}

/// what one video is made of
struct Job { pages: Vec<Vec<Op>>, film: Film, wav: Option<(PathBuf, Wav)>, out: PathBuf }

impl Job {
    /// the files read (None: one can't be, or there's nothing to make)
    fn read(list: &str, frames: &str, sound: &str, out: &str) -> Option<Job> {
        let pages = pages(&std::fs::read_to_string(list).ok()?);
        let film = film(&std::fs::read_to_string(frames).ok()?)?;
        if pages.is_empty() || out.is_empty() { return None }
        let wav = match sound {
            "" => None,
            s => Some((PathBuf::from(s), wav(Path::new(s)).ok()?)),
        };
        Some(Job { pages, film, wav, out: PathBuf::from(out) })
    }
}

// ---- the picture ----

/// BGRA (y down, w · 4 bytes a row) made NV12 into `dst` (the frame's: fw × fh, its luma then its chroma, a byte
/// of each a pixel, U and V side by side for each 2 × 2), at (ox, oy): the part w × h (all even) given. BT.709,
/// 16 to 235 (the video's colour as it says: `colour`)
fn to_nv12(src: &[u8], (w, h): (usize, usize), dst: &mut [u8], (fw, fh): (usize, usize), (ox, oy): (usize, usize)) {
    let (luma, chroma) = dst.split_at_mut(fw * fh);
    for y in (0..h).step_by(2) {
        for x in (0..w).step_by(2) {
            let (mut r4, mut g4, mut b4) = (0i32, 0i32, 0i32);
            for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let i = ((y + dy) * w + x + dx) * 4;
                let (b, g, r) = (src[i] as i32, src[i + 1] as i32, src[i + 2] as i32);
                luma[(oy + y + dy) * fw + ox + x + dx] = (((47 * r + 157 * g + 16 * b + 128) >> 8) + 16) as u8;
                (r4, g4, b4) = (r4 + r, g4 + g, b4 + b);
            }
            let c = ((oy + y) / 2) * fw + ox + x;
            chroma[c] = (((-26 * r4 - 86 * g4 + 112 * b4 + 512) >> 10) + 128).clamp(16, 240) as u8;
            chroma[c + 1] = (((112 * r4 - 102 * g4 - 10 * b4 + 512) >> 10) + 128).clamp(16, 240) as u8;
        }
    }
}

/// how much of pixel p (p to p + 1) is within a to b
fn cover(p: usize, a: f64, b: f64) -> f64 { ((p as f64 + 1.0).min(b) - (p as f64).max(a)).clamp(0.0, 1.0) }

/// the cursor (x, top, bottom: pixels) blended over the shot's picture (BGRA) where it is, and those pixels made
/// NV12 into the frame's: its sides antialiased, as macOS's CoreGraphics fills it
fn draw_cursor(nv12: &mut [u8], shot: &[u8], film: &Film, (x, y1, y2): (f64, f64, f64)) {
    let (w, h) = (film.w as usize, film.h as usize);
    let half = film.cursor_px.max(1.0) / 2.0;
    let (x0, x1) = (x - half, x + half);
    let clamp = |v: f64, hi: usize| (v.max(0.0) as usize).min(hi);
    // (the pixels it touches, out to even ones: two by two share their colour)
    let (px0, px1) = (clamp(x0.floor(), w) & !1, (clamp(x1.ceil(), w) + 1).min(w) & !1);
    let (py0, py1) = (clamp(y1.floor(), h) & !1, (clamp(y2.ceil(), h) + 1).min(h) & !1);
    if px1 <= px0 || py1 <= py0 { return }
    let (rw, rh) = (px1 - px0, py1 - py0);
    let [cr, cg, cb, ca] = film.cursor;
    let ink = [cb * 255.0, cg * 255.0, cr * 255.0];
    let mut patch = vec![0u8; rw * rh * 4];
    for y in 0..rh {
        let row = &shot[((py0 + y) * w + px0) * 4..((py0 + y) * w + px1) * 4];
        let cy = cover(py0 + y, y1, y2);
        for x in 0..rw {
            let a = ca * cy * cover(px0 + x, x0, x1);
            let (s, d) = (&row[x * 4..x * 4 + 4], &mut patch[(y * rw + x) * 4..(y * rw + x) * 4 + 4]);
            for k in 0..3 { d[k] = (s[k] as f64 * (1.0 - a) + ink[k] * a).round() as u8 }
            d[3] = 255;
        }
    }
    to_nv12(&patch, (rw, rh), nv12, (w, h), (px0, py0));
}

/// a shot's picture, BGRA (y down): what's around, white within its clip, its page drawn there
unsafe fn draw_shot(f: &Factories, wic: &IWICImagingFactory, fonts: &mut Fonts, pages: &[Vec<Op>], s: &Shot, w: u32, h: u32) -> windows::core::Result<Vec<u8>> {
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
    rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    rt.BeginDraw();
    let [r, g, b] = s.around.map(|c| c as f32);
    rt.Clear(Some(&D2D1_COLOR_F { r, g, b, a: 1.0 }));
    let [cx, cy, cw, ch] = s.clip.map(|c| c as f32);
    let clip = D2D_RECT_F { left: cx, top: cy, right: cx + cw, bottom: cy + ch };
    let mut brushes = Brushes::default();
    rt.FillRectangle(&clip, &brushes.get(&rt, [1.0; 4])?);
    if let Some(ops) = s.page.checked_sub(1).and_then(|p| pages.get(p)) {
        rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        // (the list's points, the shot's mm)
        let k = (s.scale * 25.4 / 72.0) as f32;
        rt.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: s.dx as f32, M32: s.dy as f32 });
        let drawn = draw_ops(&rt, &f.base(), fonts, &mut brushes, ops, None);
        rt.SetTransform(&Matrix3x2::identity());
        rt.PopAxisAlignedClip();
        drawn?;
    }
    rt.EndDraw(None, None)?;
    drop(rt);
    let mut px = vec![0u8; w as usize * h as usize * 4];
    bmp.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
    Ok(px)
}

// ---- the encoding ----

/// how far ahead of the picture its sound is written (100 ns units), for the file's two to be interleaved
const LEAD: i64 = 5_000_000;
/// the sound written a stretch at a time (frames of samples: a tenth of a second at 48 kHz)
const CHUNK: u64 = 4800;
/// the video's bit rate, and its sound's (bytes a second: 192 kbit/s, the most Windows's AAC encoder takes)
const VIDEO_BPS: u32 = 40_000_000;
const AAC_BYTES: u32 = 24_000;

/// Media Foundation's few functions used here, found when a video is first asked for, not imported: Windows's N
/// editions have no Media Foundation (until its Media Feature Pack is added), and REAPER's extension must load
/// there all the same, with no video
mod mf {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    use windows::core::{w, Error, Interface, Result, HRESULT, PCWSTR};
    use windows::Win32::Foundation::E_NOINTERFACE;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

    type Out = *mut *mut c_void;
    type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
    type Shutdown = unsafe extern "system" fn() -> HRESULT;
    type Attributes = unsafe extern "system" fn(Out, u32) -> HRESULT;
    type Made = unsafe extern "system" fn(Out) -> HRESULT;
    type Buffer = unsafe extern "system" fn(u32, Out) -> HRESULT;
    type SinkWriter = unsafe extern "system" fn(PCWSTR, *mut c_void, *mut c_void, Out) -> HRESULT;
    struct Fns { startup: Startup, shutdown: Shutdown, attributes: Attributes, media_type: Made, memory_buffer: Buffer, sample: Made, sink_writer: SinkWriter }

    fn fns() -> Option<&'static Fns> {
        static FNS: OnceLock<Option<Fns>> = OnceLock::new();
        FNS.get_or_init(|| unsafe {
            // (from System32 alone: no DLL of the same name beside REAPER's taken instead)
            let plat = LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let rw = LoadLibraryExW(w!("mfreadwrite.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            macro_rules! get {
                ($dll:expr, $name:literal, $t:ty) => {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, $t>(GetProcAddress($dll, windows::core::s!($name))?)
                };
            }
            Some(Fns {
                startup: get!(plat, "MFStartup", Startup),
                shutdown: get!(plat, "MFShutdown", Shutdown),
                attributes: get!(plat, "MFCreateAttributes", Attributes),
                media_type: get!(plat, "MFCreateMediaType", Made),
                memory_buffer: get!(plat, "MFCreateMemoryBuffer", Buffer),
                sample: get!(plat, "MFCreateSample", Made),
                sink_writer: get!(rw, "MFCreateSinkWriterFromURL", SinkWriter),
            })
        }).as_ref()
    }
    // (an error with a code alone: Error::new's message would import WinRT's error functions, not on Windows 7)
    fn table() -> Result<&'static Fns> { fns().ok_or_else(|| Error::from(E_NOINTERFACE)) }
    /// what a function made, as the interface it is
    unsafe fn made<T: Interface>(f: impl FnOnce(Out) -> HRESULT) -> Result<T> {
        let mut p = std::ptr::null_mut();
        f(&mut p).ok()?;
        if p.is_null() { return Err(Error::from(E_NOINTERFACE)) }
        Ok(T::from_raw(p))
    }

    /// whether it's there
    pub fn there() -> bool { fns().is_some() }
    pub unsafe fn startup() -> Result<()> { (table()?.startup)(MF_VERSION, MFSTARTUP_FULL).ok() }
    pub unsafe fn shutdown() { if let Some(f) = fns() { let _ = (f.shutdown)(); } }
    pub unsafe fn attributes(n: u32) -> Result<IMFAttributes> { let f = table()?; made(|p| (f.attributes)(p, n)) }
    pub unsafe fn media_type() -> Result<IMFMediaType> { let f = table()?; made(|p| (f.media_type)(p)) }
    pub unsafe fn memory_buffer(n: u32) -> Result<IMFMediaBuffer> { let f = table()?; made(|p| (f.memory_buffer)(n, p)) }
    pub unsafe fn sample() -> Result<IMFSample> { let f = table()?; made(|p| (f.sample)(p)) }
    pub unsafe fn sink_writer(url: &windows::core::HSTRING, attrs: &IMFAttributes) -> Result<IMFSinkWriter> {
        let f = table()?;
        made(|p| (f.sink_writer)(PCWSTR(url.as_ptr()), std::ptr::null_mut(), attrs.as_raw(), p))
    }
}

/// the video's colour, as its pixels are made (to_nv12): BT.709, 16 to 235
unsafe fn colour(t: &IMFMediaType) -> windows::core::Result<()> {
    t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)
}

/// a picture's media type: its format, size and rate (square pixels, not interlaced)
unsafe fn picture(sub: &windows::core::GUID, film: &Film) -> windows::core::Result<IMFMediaType> {
    let t = mf::media_type()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    t.SetGUID(&MF_MT_SUBTYPE, sub)?;
    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    t.SetUINT64(&MF_MT_FRAME_SIZE, (film.w as u64) << 32 | film.h as u64)?;
    t.SetUINT64(&MF_MT_FRAME_RATE, (film.fps as u64) << 32 | 1)?;
    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
    colour(&t)?;
    Ok(t)
}

/// a sound's media type: its format, rate and channels
unsafe fn sound(sub: &windows::core::GUID, w: &Wav) -> windows::core::Result<IMFMediaType> {
    let t = mf::media_type()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
    t.SetGUID(&MF_MT_SUBTYPE, sub)?;
    t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
    t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, w.rate)?;
    t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, w.channels as u32)?;
    Ok(t)
}

/// the .mp4's writer, its picture's stream and its sound's (`hardware`: the graphics card's encoder allowed)
unsafe fn writer(job: &Job, hardware: bool) -> windows::core::Result<(IMFSinkWriter, u32, Option<u32>)> {
    let attrs = mf::attributes(2)?;
    attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, hardware as u32)?;
    attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
    let w = mf::sink_writer(&HSTRING::from(job.out.as_os_str()), &attrs)?;
    let film = &job.film;
    let out = picture(&MFVideoFormat_H264, film)?;
    out.SetUINT32(&MF_MT_AVG_BITRATE, VIDEO_BPS)?;
    out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
    out.SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, film.fps)?;
    let vs = w.AddStream(&out)?;
    let input = picture(&MFVideoFormat_NV12, film)?;
    input.SetUINT32(&MF_MT_DEFAULT_STRIDE, film.w)?;
    // (no B-frames: Windows's own encoder puts them in at High, and the .mp4, with no edit list to take their delay
    // back, then shows each picture a frame after its sound)
    let enc = mf::attributes(1)?;
    enc.SetUINT32(&CODECAPI_AVEncMPVDefaultBPictureCount, 0)?;
    w.SetInputMediaType(vs, &input, &enc)?;
    let aus = match &job.wav {
        Some((_, wav)) => {
            let out = sound(&MFAudioFormat_AAC, wav)?;
            out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, AAC_BYTES)?;
            out.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;   // (raw AAC, as an .mp4 holds it)
            let s = w.AddStream(&out)?;
            let input = sound(&MFAudioFormat_PCM, wav)?;
            input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, wav.channels as u32 * 2)?;
            input.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, wav.rate * wav.channels as u32 * 2)?;
            w.SetInputMediaType(s, &input, None::<&IMFAttributes>)?;
            Some(s)
        }
        None => None,
    };
    w.BeginWriting()?;
    Ok((w, vs, aus))
}

/// a sample of `bytes`, at `time` for `dur` (100 ns units)
unsafe fn sample(bytes: usize, time: i64, dur: i64, fill: impl FnOnce(&mut [u8])) -> windows::core::Result<IMFSample> {
    let buf = mf::memory_buffer(bytes as u32)?;
    let mut p = std::ptr::null_mut();
    buf.Lock(&mut p, None, None)?;
    fill(std::slice::from_raw_parts_mut(p, bytes));
    buf.Unlock()?;
    buf.SetCurrentLength(bytes as u32)?;
    let s = mf::sample()?;
    s.AddBuffer(&buf)?;
    s.SetSampleTime(time)?;
    s.SetSampleDuration(dur)?;
    Ok(s)
}

/// the sound being written: its WAV's samples read as they go, made 16-bit; how many are written, how many go in
/// (the picture's length: what's past its end left out)
struct Sound { file: BufReader<File>, wav: Wav, done: u64, total: u64 }

impl Sound {
    fn open(path: &Path, wav: Wav, secs: f64) -> Result<Sound, String> {
        let mut file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        file.seek(SeekFrom::Start(wav.offset)).map_err(|e| format!("{}: {e}", path.display()))?;
        let total = (wav.len / wav.frame_bytes()).min((secs * wav.rate as f64).round() as u64);
        Ok(Sound { file: BufReader::with_capacity(1 << 16, file), wav, done: 0, total })
    }
    /// the time `frames` frames of it take (100 ns units)
    fn time(&self, frames: u64) -> i64 { (frames as i128 * 10_000_000 / self.wav.rate as i128) as i64 }
    /// its samples written up to `until` (100 ns units)
    unsafe fn write(&mut self, w: &IMFSinkWriter, stream: u32, until: i64) -> Result<(), String> {
        while self.done < self.total && self.time(self.done) < until {
            let n = CHUNK.min(self.total - self.done);
            let mut raw = vec![0u8; (n * self.wav.frame_bytes()) as usize];
            self.file.read_exact(&mut raw).map_err(|e| format!("the sound couldn't be read: {e}"))?;
            let pcm = to_16(&raw, self.wav.bits, self.wav.float);
            let (t, d) = (self.time(self.done), self.time(self.done + n) - self.time(self.done));
            let s = sample(pcm.len(), t, d, |b| b.copy_from_slice(&pcm)).map_err(|e| why("the sound couldn't be encoded", &e))?;
            w.WriteSample(stream, &s).map_err(|e| why("the sound couldn't be encoded", &e))?;
            self.done += n;
        }
        Ok(())
    }
}

/// samples (little-endian: 16, 24 or 32-bit integers, or 32-bit floats) as 16-bit ones
fn to_16(raw: &[u8], bits: u16, float: bool) -> Vec<u8> {
    let step = (bits / 8) as usize;
    if step == 2 { return raw.to_vec() }
    let mut out = Vec::with_capacity(raw.len() / step * 2);
    for s in raw.chunks_exact(step) {
        let v = if float {
            (f32::from_le_bytes([s[0], s[1], s[2], s[3]]).clamp(-1.0, 1.0) * 32767.0).round() as i16
        } else {
            i16::from_le_bytes([s[step - 2], s[step - 1]])
        };
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// why something failed, as Windows says
fn why(what: &str, e: &windows::core::Error) -> String {
    let m = e.message();
    let m = m.trim().trim_end_matches('.');
    if m.is_empty() { format!("{what} ({:#010x})", e.code().0) } else { format!("{what}: {m} ({:#010x})", e.code().0) }
}

/// COM and Media Foundation, for this thread while it encodes
struct Started(bool);
impl Drop for Started {
    fn drop(&mut self) {
        unsafe {
            mf::shutdown();
            if self.0 { CoUninitialize() }
        }
    }
}

/// the video made: true once written, false cancelled (Err: why not)
fn encode(job: &Job) -> Result<bool, String> {
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        mf::startup().map_err(|e| why("Media Foundation isn't there", &e))?;
        let _started = Started(com);
        let f = Factories::new().map_err(|e| why("Direct2D isn't there", &e))?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(|e| why("WIC isn't there", &e))?;
        let mut fonts = Fonts::new(&f.dwrite).map_err(|e| why("DirectWrite isn't there", &e))?;
        // (the graphics card's encoder, else Windows's own)
        let (w, vs, aus) = writer(job, true).or_else(|_| writer(job, false)).map_err(|e| why("the video couldn't be started", &e))?;
        let film = &job.film;
        let (fw, fh, n) = (film.w as usize, film.h as usize, film.frames.len());
        let time = |k: usize| (k as i128 * 10_000_000 / film.fps as i128) as i64;
        let mut sound = match (&job.wav, aus) {
            (Some((path, wav)), Some(s)) => Some((Sound::open(path, *wav, n as f64 / film.fps as f64)?, s)),
            _ => None,
        };
        let size = fw * fh * 3 / 2;
        let mut held: Option<(usize, Vec<u8>, Vec<u8>)> = None;
        for (k, fr) in film.frames.iter().enumerate() {
            if STOP.load(Ordering::SeqCst) { return Ok(false) }
            if held.as_ref().map(|h| h.0) != Some(fr.shot) {
                held.take();   // (the last shot's pictures let go first)
                let px = draw_shot(&f, &wic, &mut fonts, &job.pages, &film.shots[fr.shot], film.w, film.h).map_err(|e| why("a page couldn't be drawn", &e))?;
                let mut nv12 = vec![0u8; size];
                to_nv12(&px, (fw, fh), &mut nv12, (fw, fh), (0, 0));
                held = Some((fr.shot, px, nv12));
            }
            let Some((_, px, nv12)) = &held else { unreachable!() };
            let s = sample(size, time(k), time(k + 1) - time(k), |b| {
                b.copy_from_slice(nv12);
                if let Some(c) = fr.cursor { draw_cursor(b, px, film, c) }
            }).map_err(|e| why("a frame couldn't be made", &e))?;
            if let Some((snd, st)) = &mut sound { snd.write(&w, *st, time(k + 1) + LEAD)? }
            w.WriteSample(vs, &s).map_err(|e| why("a frame couldn't be encoded", &e))?;
            DONE.store(k + 1, Ordering::SeqCst);
        }
        if let Some((snd, st)) = &mut sound { snd.write(&w, *st, i64::MAX)? }
        if STOP.load(Ordering::SeqCst) { return Ok(false) }
        w.Finalize().map_err(|e| why("the video couldn't be finished", &e))?;
        Ok(true)
    }
}

// ---- its state, as the editor asks after it ----

/// 0 running, 2 written, -1 failed, -2 cancelled, -3 none started
static STATE: AtomicI32 = AtomicI32::new(-3);
static DONE: AtomicUsize = AtomicUsize::new(0);
static TOTAL: AtomicUsize = AtomicUsize::new(0);
static STOP: AtomicBool = AtomicBool::new(false);
static WHY: Mutex<Option<CString>> = Mutex::new(None);
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

fn said(why: &str) { *WHY.lock().unwrap_or_else(|e| e.into_inner()) = CString::new(why.replace('\0', "")).ok() }

/// a video started: its pages' drawing list, its frames (the Film text), its sound (a WAV; "": none) and the
/// .mp4 to write. Whether it was (false: one is running, what it's given can't be read, or Windows has no Media
/// Foundation)
pub fn start(list: &str, frames: &str, sound: &str, out: &str) -> bool {
    if STATE.load(Ordering::SeqCst) == 0 || !mf::there() { return false }
    let Some(job) = Job::read(list, frames, sound, out) else { return false };
    if let Some(t) = THREAD.lock().unwrap_or_else(|e| e.into_inner()).take() { let _ = t.join(); }
    let _ = std::fs::remove_file(&job.out);
    said("");
    TOTAL.store(job.film.frames.len(), Ordering::SeqCst);
    DONE.store(0, Ordering::SeqCst);
    STOP.store(false, Ordering::SeqCst);
    STATE.store(0, Ordering::SeqCst);
    let run = move || {
        let r = std::panic::catch_unwind(|| encode(&job)).unwrap_or_else(|_| Err("the encoder failed".into()));
        if !matches!(r, Ok(true)) { let _ = std::fs::remove_file(&job.out); }
        if let Err(w) = &r { said(w) }
        STATE.store(match r { Ok(true) => 2, Ok(false) => -2, Err(_) => -1 }, Ordering::SeqCst);
    };
    match std::thread::Builder::new().name("ravel-video".into()).spawn(run) {
        Ok(t) => { *THREAD.lock().unwrap_or_else(|e| e.into_inner()) = Some(t); true }
        Err(_) => { STATE.store(-3, Ordering::SeqCst); false }
    }
}

/// how far it is: 0 to 1 while it runs, 2 once written, -1 failed, -2 cancelled (its file then deleted), -3 none
pub fn progress() -> f64 {
    match STATE.load(Ordering::SeqCst) {
        0 => match TOTAL.load(Ordering::SeqCst) { 0 => 0.0, t => (DONE.load(Ordering::SeqCst) as f64 / t as f64).min(1.0) },
        s => s as f64,
    }
}

/// the one running stopped (its file deleted)
pub fn cancel() { if STATE.load(Ordering::SeqCst) == 0 { STOP.store(true, Ordering::SeqCst) } }

/// why the last one failed ("": it didn't)
pub fn error() -> String { WHY.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|c| c.to_string_lossy().into_owned()).unwrap_or_default() }

/// the one running stopped, and waited for (the extension unloaded)
pub fn shutdown() {
    cancel();
    if let Some(t) = THREAD.lock().unwrap_or_else(|e| e.into_inner()).take() { let _ = t.join(); }
}

// ---- as the editor finds them (app.rs's ScoreEditor_Video*) ----

unsafe fn text<'a>(p: *const c_char) -> std::borrow::Cow<'a, str> {
    if p.is_null() { "".into() } else { CStr::from_ptr(p).to_string_lossy() }
}
unsafe extern "C" fn video_start(list: *const c_char, frames: *const c_char, sound: *const c_char, out: *const c_char) -> c_int {
    let (l, f, s, o) = (text(list), text(frames), text(sound), text(out));
    std::panic::catch_unwind(|| start(&l, &f, &s, &o)).unwrap_or(false) as c_int
}
extern "C" fn video_progress() -> f64 { progress() }
extern "C" fn video_cancel() { cancel() }
extern "C" fn video_error() -> *const c_char {
    let kept = WHY.lock().unwrap_or_else(|e| e.into_inner());
    // (kept until the next video: the editor reads it at once)
    kept.as_ref().map_or(c"".as_ptr(), |c| c.as_ptr())
}

/// The encoder's functions registered as REAPER takes an extension's, for the editor alone (GetFunc), not
/// ReaScript (API_ only, as macOS's extension registers them). None where Windows has no Media Foundation (an N
/// edition): the Export panel's Video then greyed out
///
/// # Safety
/// `register` must be REAPER's plugin_register, or work as it does.
pub unsafe fn register(register: crate::Register) {
    if !mf::there() { return }
    let fns: [(&CStr, *mut c_void); 4] = [
        (c"API_ScoreEditor_VideoStart", video_start as unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, *const c_char) -> c_int as *mut c_void),
        (c"API_ScoreEditor_VideoProgress", video_progress as extern "C" fn() -> f64 as *mut c_void),
        (c"API_ScoreEditor_VideoCancel", video_cancel as extern "C" fn() as *mut c_void),
        (c"API_ScoreEditor_VideoError", video_error as extern "C" fn() -> *const c_char as *mut c_void),
    ];
    for (name, f) in fns { register(name.as_ptr(), f); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn films_read() {
        let f = film("V 8 4 30 2\nC 0.5 0.5 0.9 0.9 4\nS 1 2.0 3 4 1 0 6 4 0.3 0.3 0.3\nF 0 2.50 1.00 3.00\nF 0\n").unwrap();
        assert_eq!((f.w, f.h, f.fps, f.cursor, f.cursor_px), (8, 4, 30, [0.5, 0.5, 0.9, 0.9], 4.0));
        assert_eq!(f.shots, vec![Shot { page: 1, scale: 2.0, dx: 3.0, dy: 4.0, clip: [1.0, 0.0, 6.0, 4.0], around: [0.3; 3] }]);
        assert_eq!(f.frames, vec![Frame { shot: 0, cursor: Some((2.5, 1.0, 3.0)) }, Frame { shot: 0, cursor: None }]);
        assert!(film("V 8 4 30 1\nS 1 2 3 4 1 0 6 4 1 1 1\nF 1\n").is_none(), "a frame's shot not there");
        assert!(film("V 7 4 30 1\nS 1 2 3 4 1 0 6 4 1 1 1\nF 0\n").is_none(), "an odd width");
        assert!(film("V 8 4 30 0\nS 1 2 3 4 1 0 6 4 1 1 1\n").is_none(), "no frames");
    }

    #[test]
    fn music_text_on_its_baseline() {
        // (a glyph as export.rs writes it: E Leland em=4 at y=10 becomes T at its cell's top; read back, the glyph)
        let list = score_core::export::list(&score_core::pages::Paper { w: 210.0, h: 297.0, ..Default::default() },
                                            &["C 0 0 0 1\nE Leland 4 0 0 5 10 e0a4\nT Arial 12 1 0 5 20 4b\n".into()]);
        let p = pages(&list);
        assert_eq!(p.len(), 1);
        match &p[0][1] {
            Op::Glyph { face, em, x, y, .. } => assert!(face == "Leland" && (em - 4.0).abs() < 1e-4 && (x - 5.0).abs() < 1e-4 && (y - 10.0).abs() < 1e-3, "{em} {y}"),
            op => panic!("not a glyph: {op:?}"),
        }
        assert!(matches!(&p[0][2], Op::Text { face, size, bold: true, .. } if face == "Arial" && *size == 12.0), "text kept as text");
    }

    #[test]
    fn nv12() {
        // (white, black and the cursor's purple, as BT.709 at 16 to 235 has them)
        let mut px = vec![255u8; 4 * 4 * 4];
        for i in 0..4 { px[(4 + i) * 4..(4 + i) * 4 + 3].copy_from_slice(&[0, 0, 0]) }
        let mut out = vec![0u8; 4 * 4 * 3 / 2];
        to_nv12(&px, (4, 4), &mut out, (4, 4), (0, 0));
        assert_eq!(&out[0..8], &[235, 235, 235, 235, 16, 16, 16, 16]);
        assert_eq!(&out[16..20], &[128, 128, 128, 128], "grey: no colour");
        let film = Film { w: 4, h: 4, fps: 30, cursor: [0.0, 0.0, 1.0, 1.0], cursor_px: 2.0, shots: vec![], frames: vec![] };
        let white = vec![255u8; 4 * 4 * 4];
        let mut f = vec![0u8; 24];
        to_nv12(&white, (4, 4), &mut f, (4, 4), (0, 0));
        draw_cursor(&mut f, &white, &film, (1.0, 0.0, 4.0));
        assert!(f[0] < 64 && f[2] == 235, "the cursor's two columns blue, the rest white: {:?}", &f[0..4]);
        assert!(f[16] > 200 && f[17] < 128, "blue: U high, V low: {:?}", &f[16..20]);
    }

    #[test]
    fn wav_headers() {
        let dir = std::env::temp_dir().join(format!("ravel-video-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, tag: u16, ch: u16, rate: u32, bits: u16, extra: &[u8], data: &[u8]| {
            let mut d = b"RIFF\0\0\0\0WAVE".to_vec();
            d.extend_from_slice(b"JUNK\x04\0\0\0abcd");
            d.extend_from_slice(b"fmt \x10\0\0\0");
            for v in [tag, ch] { d.extend_from_slice(&v.to_le_bytes()) }
            d.extend_from_slice(&rate.to_le_bytes());
            d.extend_from_slice(&(rate * ch as u32 * bits as u32 / 8).to_le_bytes());
            for v in [ch * bits / 8, bits] { d.extend_from_slice(&v.to_le_bytes()) }
            d.extend_from_slice(extra);
            d.extend_from_slice(b"data");
            d.extend_from_slice(&(data.len() as u32).to_le_bytes());
            d.extend_from_slice(data);
            let p = dir.join(name);
            std::fs::write(&p, d).unwrap();
            p
        };
        let w = wav(&write("a.wav", 1, 2, 48000, 16, b"", &[0; 16])).unwrap();
        assert_eq!((w.rate, w.channels, w.bits, w.float, w.offset, w.len), (48000, 2, 16, false, 12 + 12 + 24 + 8, 16));
        assert!(wav(&write("b.wav", 1, 2, 96000, 16, b"", &[0; 16])).is_err(), "96 kHz");
        assert!(wav(&write("c.wav", 1, 6, 48000, 16, b"", &[0; 16])).is_err(), "six channels");
        assert!(wav(&write("d.wav", 3, 1, 44100, 32, b"", &[0; 16])).unwrap().float);
        assert_eq!(to_16(&[0x00, 0x00, 0x80, 0xff, 0xff, 0x7f], 24, false), vec![0x00, 0x80, 0xff, 0x7f]);
        assert_eq!(to_16(&1.0f32.to_le_bytes(), 32, true), 32767i16.to_le_bytes().to_vec());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
