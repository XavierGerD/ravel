//! The Windows video encoder (src/video.rs's ScoreEditor_Video*), on its own, as tests/video_mac.m checks macOS's:
//! two pages of drawing, three seconds of frames over them (video.rs's Film text, written here by hand), a tone for
//! the sound. It checks the .mp4 written (4K, H.264, AAC, three seconds; a frame's page white, the cursor purple,
//! what's around grey, a staff line dark), that one runs at a time, that a cancelled one leaves no file, and that
//! one without sound has the picture alone. Read back with Media Foundation's source reader.
#![cfg(windows)]

use std::path::Path;
use std::time::{Duration, Instant};

use score_win::video;
use windows::core::{Interface, HSTRING, PROPVARIANT};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;

/// a 16-bit stereo WAV at 48 kHz: a tone of `secs`
fn tone(path: &Path, secs: f64) {
    let n = (secs * 48000.0) as u32;
    let mut d = b"RIFF".to_vec();
    d.extend_from_slice(&(36 + n * 4).to_le_bytes());
    d.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    d.extend_from_slice(&48000u32.to_le_bytes());
    d.extend_from_slice(&(48000u32 * 4).to_le_bytes());
    d.extend_from_slice(b"\x04\0\x10\0data");
    d.extend_from_slice(&(n * 4).to_le_bytes());
    for i in 0..n {
        let v = (8000.0 * (2.0 * std::f64::consts::PI * 440.0 * i as f64 / 48000.0).sin()) as i16;
        d.extend_from_slice(&v.to_le_bytes());
        d.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, d).unwrap();
}

/// how it ended: 2 written, -1 failed, -2 cancelled
fn wait_for() -> f64 {
    let t = Instant::now();
    while (0.0..=1.0).contains(&video::progress()) && t.elapsed() < Duration::from_secs(300) { std::thread::sleep(Duration::from_millis(10)) }
    video::progress()
}

/// what the .mp4 holds: its video's size, rate and codec, its sound's codec (none: no sound), its length (seconds)
struct Read { size: (u32, u32), fps: (u32, u32), video: windows::core::GUID, audio: Option<windows::core::GUID>, secs: f64 }

unsafe fn read(path: &Path) -> Read {
    let r = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None::<&IMFAttributes>).unwrap();
    let v = r.GetNativeMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0).unwrap();
    let size = v.GetUINT64(&MF_MT_FRAME_SIZE).unwrap();
    let fps = v.GetUINT64(&MF_MT_FRAME_RATE).unwrap();
    let audio = r.GetNativeMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, 0).ok().map(|a| a.GetGUID(&MF_MT_SUBTYPE).unwrap());
    let d = r.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION).unwrap();
    let secs = u64::try_from(&d).unwrap() as f64 / 1e7;
    Read { size: ((size >> 32) as u32, size as u32), fps: ((fps >> 32) as u32, fps as u32), video: v.GetGUID(&MF_MT_SUBTYPE).unwrap(), audio, secs }
}

/// the frame at t seconds, decoded: a pixel of it as (r, g, b) out of 255, from its NV12 (BT.709, 16 to 235)
struct Picture { px: Vec<u8>, pitch: usize, rows: usize }
impl Picture {
    fn rgb(&self, x: usize, y: usize) -> [i32; 3] {
        let yy = self.px[y * self.pitch + x] as f64 - 16.0;
        let c = self.rows * self.pitch + (y / 2) * self.pitch + (x & !1);
        let (u, v) = (self.px[c] as f64 - 128.0, self.px[c + 1] as f64 - 128.0);
        let k = |f: f64| (f.round() as i32).clamp(0, 255);
        [k(1.164 * yy + 1.793 * v), k(1.164 * yy - 0.213 * u - 0.533 * v), k(1.164 * yy + 2.112 * u)]
    }
}

unsafe fn frame_at(path: &Path, t: f64) -> Picture {
    let r = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None::<&IMFAttributes>).unwrap();
    let vs = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    let want = MFCreateMediaType().unwrap();
    want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
    want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12).unwrap();
    r.SetCurrentMediaType(vs, None, &want).unwrap();
    let at = (t * 1e7) as i64;
    r.SetCurrentPosition(&windows::core::GUID::zeroed(), &PROPVARIANT::from(at)).unwrap();
    loop {
        let (mut flags, mut time, mut sample) = (0u32, 0i64, None);
        r.ReadSample(vs, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample)).unwrap();
        assert_eq!(flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32, 0, "no frame at {t} s");
        let Some(s) = sample else { continue };
        if time + 10_000 < at { continue }
        let buf = s.GetBufferByIndex(0).unwrap();
        let rows = r.GetCurrentMediaType(vs).unwrap().GetUINT64(&MF_MT_FRAME_SIZE).unwrap() as u32 as usize;
        let (mut p, mut pitch) = (std::ptr::null_mut(), 0i32);
        let b2: Option<IMF2DBuffer> = buf.cast().ok();
        let (px, pitch) = match &b2 {
            Some(b) => {
                b.Lock2D(&mut p, &mut pitch).unwrap();
                let len = b.GetContiguousLength().unwrap() as usize;
                let px = std::slice::from_raw_parts(p, len).to_vec();
                b.Unlock2D().unwrap();
                (px, pitch as usize)
            }
            None => {
                let mut len = 0u32;
                buf.Lock(&mut p, None, Some(&mut len)).unwrap();
                let px = std::slice::from_raw_parts(p, len as usize).to_vec();
                buf.Unlock().unwrap();
                let w = (r.GetCurrentMediaType(vs).unwrap().GetUINT64(&MF_MT_FRAME_SIZE).unwrap() >> 32) as usize;
                (px, w)
            }
        };
        // (the luma's rows as the buffer has them: the chroma after them)
        let rows = (px.len() * 2 / (3 * pitch)).max(rows);
        return Picture { px, pitch, rows };
    }
}

#[test]
fn a_video_written() {
    let dir = std::env::temp_dir().join(format!("ravel-video-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (list, film, wav, mp4) = (dir.join("video.list"), dir.join("video.film"), dir.join("video.wav"), dir.join("video.mp4"));
    // (two A4 pages, in points: five black staff lines, a word)
    let mut l = String::new();
    for _ in 0..2 {
        l.push_str("P 595.276 841.890\nC 0 0 0 1\n");
        for i in 0..5 { l.push_str(&format!("R 34 {} 527 0.8\n", 100 + 6 * i)) }
        l.push_str("T Arial 20 0 0 34 60 4b79726965\n");
    }
    std::fs::write(&list, l).unwrap();
    // (page mode, scale 2160 / 297 px a mm: 90 frames, page 1 then page 2, the cursor moving right)
    let k = 2160.0 / 297.0;
    let dx = (3840.0 - 210.0 * k) / 2.0;
    let mut f = String::from("V 3840 2160 30 90\nC 0.5686 0.5176 0.8510 0.9500 6\n");
    for p in 1..=2 { f.push_str(&format!("S {p} {k} {dx} 0 {dx} 0 {} 2160 0.3 0.31 0.34\n", 210.0 * k)) }
    for i in 0..90 { f.push_str(&format!("F {} {} {} {}\n", if i < 45 { 0 } else { 1 }, dx + (20 + i) as f64 * k, 30.0 * k, 50.0 * k)) }
    std::fs::write(&film, f).unwrap();
    tone(&wav, 3.0);
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let (list, film, wav, mp4s) = (s(&list), s(&film), s(&wav), s(&mp4));

    assert_eq!(video::progress(), -3.0, "none started");
    assert!(!video::start(&list, &film, &s(&dir.join("none.wav")), &mp4s), "a sound that isn't there: not started");
    let t = Instant::now();
    assert!(video::start(&list, &film, &wav, &mp4s));
    assert!(!video::start(&list, &film, &wav, &mp4s), "one at a time");
    let done = wait_for();
    assert_eq!(done, 2.0, "not written: {}", video::error());
    println!("written in {:.1} s: {}", t.elapsed().as_secs_f64(), mp4.display());

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
        let m = read(&mp4);
        assert_eq!((m.size, m.fps), ((3840, 2160), (30, 1)));
        assert_eq!((m.video, m.audio), (MFVideoFormat_H264, Some(MFAudioFormat_AAC)));
        assert!((m.secs - 3.0).abs() < 0.05, "three seconds: {}", m.secs);

        let px = |x: f64, y: f64| (x.round() as usize, y.round() as usize);
        let pic = frame_at(&mp4, 1.0);
        // (frame 30, at 1 s: the cursor at 50 mm, across 30..50 mm down; purple, blue well over red and green, a thin
        // line's colour paler for H.264's halved colour)
        let (x, y) = px(dx + 50.0 * k, 40.0 * k);
        let c = pic.rgb(x, y);
        assert!(c[2] > c[0] + 30 && c[2] > c[1] + 30 && c[0] < 200, "the cursor: {c:?}");
        let (x, y) = px(dx + 150.0 * k, 200.0 * k);
        let c = pic.rgb(x, y);
        assert!(c.iter().all(|&v| v > 240), "the page: {c:?}");
        let c = pic.rgb(40, 1000);
        assert!((c[0] - 77).abs() < 12 && (c[2] - 87).abs() < 12, "around it: {c:?}");
        let (x, y) = px(dx + 100.0 * k, (100.0 + 12.0 + 0.4) * 25.4 / 72.0 * k);
        let c = pic.rgb(x, y);
        assert!(c[0] < 80, "a staff line: {c:?}");
        // (the word, drawn: some of its pixels dark)
        let (x0, y0) = px(dx + 34.0 * 25.4 / 72.0 * k, 60.0 * 25.4 / 72.0 * k);
        let dark = (0..(60.0 * 25.4 / 72.0 * k) as usize).flat_map(|i| (0..(20.0 * 25.4 / 72.0 * k) as usize).map(move |j| (x0 + i, y0 + j)))
                                                         .filter(|&(x, y)| pic.rgb(x, y)[0] < 80).count();
        assert!(dark > 500, "the word: {dark} dark pixels");

        // (cancelled: no file left)
        assert!(video::start(&list, &film, &wav, &mp4s));
        video::cancel();
        assert_eq!(wait_for(), -2.0);
        assert!(!mp4.exists(), "a cancelled video's file deleted");
        // (no sound: the picture alone)
        assert!(video::start(&list, &film, "", &mp4s));
        assert_eq!(wait_for(), 2.0, "not written: {}", video::error());
        let m = read(&mp4);
        assert_eq!((m.video, m.audio), (MFVideoFormat_H264, None));
        let _ = MFShutdown();
    }
    let _ = std::fs::remove_dir_all(&dir);
}
