//! What the editor sends its view, drawn by this crate's own drawing: offscreen into a PNG (offscreen.rs, as
//! examples/render draws a dump), its pixels checked (B55), and in a window of its own (examples/host). The editor
//! runs on the file host as in core/score_ffi's tests, whose driver this shares (tests/common there).
#![cfg(windows)]

#[path = "../../../core/score_ffi/tests/common/mod.rs"]
#[allow(unused_imports)]                    // (its macros, for score_ffi's tests)
mod common;
use common::*;

use score_win::offscreen::{parse_dump, render_png};

/// the ribbon's height: the score below it
const TOOLBAR: u32 = 94;

fn out_dir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("score_win_drawn_{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// the long view's project on pages: 96 quarters of a flute, the title credited, the edit cursor in bar 4
fn view_dump() -> String {
    let s = Session::new(flute(48.0, &run_of(0, 96, |i| 60 + ((i + 1) * 5) % 12)).setting("page", "1").data("credit_title", "Symphony No. 1"));
    s.idle(3);
    s.h.set_edit_cursor(6.2, false, false);
    s.idle(6);
    s.dump()
}

/// a PNG's pixels as grey levels (as PIL's "L": 299 / 587 / 114 of red, green, blue), a row after another
fn grey(path: &std::path::Path) -> (usize, usize, Vec<u8>) {
    let mut dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    let n = info.color_type.samples();
    let px = buf[..info.buffer_size()].chunks(n).map(|p| match n {
        1 | 2 => p[0],
        _ => ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8,
    }).collect();
    (info.width as usize, info.height as usize, px)
}

#[test]
fn the_view_drawn_offscreen() {
    let _one = alone();
    let (dump, png) = (view_dump(), out_dir().join("view.png"));
    render_png(&parse_dump(&dump), png.to_str().unwrap()).expect("drawn");
    let size = std::fs::metadata(&png).map_or(0, |m| m.len());
    assert!(size > 2000, "a PNG of the page: {size} bytes");
    println!("(that drawing: {})", png.display());
}

/// On the view's own pixels (B55): staves of 4.5 mm at a zoom of 27 pixels a space. The staff lines evenly apart and of
/// one weight (recorded on a grid of their own first, at 11 pixels a mm, then put on the view's, they were 25 to 28
/// pixels apart), a notehead in a space halfway between its two lines, the stems and barlines at their own weights:
/// their left edge on a pixel, their width the stroke's to a fraction of a pixel (score_scene's pixel::snap_rect).
#[test]
fn the_view_on_its_own_pixels() {
    let _one = alone();
    let pitches = [57, 59, 60, 62, 64, 65, 67, 69, 71, 72, 74, 76, 77, 79, 81, 83, 84];
    let s = Session::new(flute(16.0, &line(&pitches, Q / 2)).setting("page", "1").setting("staff_mm", "4.5").size(1600.0, 700.0));
    s.idle(7);
    s.win(|w| (w.view, w.moved) = ([400.0, 350.0, 27.0], true));
    s.idle(6);
    let png = out_dir().join("heads.png");
    render_png(&parse_dump(&s.dump()), png.to_str().unwrap()).expect("drawn");
    let (fw, fh, all) = grey(&png);
    // (the score's place)
    let (x0, y0) = (80, TOOLBAR as usize);
    let (w, h) = (fw - x0, fh - y0);
    let pix = |x: usize, y: usize| all[(y + y0) * fw + x + x0];
    // a column's dark runs, top to bottom: (first, last)
    let runs = |x: usize| {
        let (mut out, mut start) = (vec![], None);
        for y in 0..h {
            let d = pix(x, y) < 110;
            if d && start.is_none() { start = Some(y) }
            if !d { if let Some(a) = start.take() { out.push((a, y - 1)) } }
        }
        out
    };
    // the staff: from the right, the first column crossing five thin lines
    let staff = (1..w).rev().map(runs).find(|rs| rs.len() == 5 && rs.iter().all(|(a, b)| b - a < 6)).expect("a staff of five lines");
    let gaps: Vec<i64> = (0..4).map(|i| staff[i + 1].0 as i64 - staff[i].0 as i64).collect();
    let mut weights: Vec<usize> = staff.iter().map(|(a, b)| b - a).collect();
    weights.sort();
    weights.dedup();
    let mids: Vec<f64> = staff.iter().map(|&(a, b)| (a + b + 1) as f64 / 2.0).collect();
    // each notehead in a space inside the staff (past the clef): its tallest column, off the space's middle
    let gap = (staff[4].0 - staff[0].0) as f64 / 4.0;
    let cols: Vec<(usize, usize, usize)> = (300..w).flat_map(|x| runs(x).into_iter().map(move |(a, b)| (x, a, b)))
        .filter(|&(_, a, b)| gap * 0.35 < (b - a + 1) as f64 && ((b - a + 1) as f64) < gap * 1.6).collect();
    let mut offs: Vec<f64> = vec![];
    for i in 0..4 {
        let (lo, hi, mid) = (staff[i].1 as f64, staff[i + 1].0 as f64, (mids[i] + mids[i + 1]) / 2.0);
        let mut found: Vec<_> = cols.iter().copied().filter(|&(_, a, b)| a as f64 >= lo - gap * 0.15 && b as f64 <= hi + gap * 0.15
            && ((a + b + 1) as f64 / 2.0 - mid).abs() < gap * 0.35).collect();
        found.sort();
        for head in found.chunk_by(|p, q| q.0 - p.0 <= 2) {
            let tallest = head.iter().fold(head[0], |t, &c| if c.2 - c.1 > t.2 - t.1 { c } else { t });
            offs.push((tallest.1 + tallest.2 + 1) as f64 / 2.0 - mid);
        }
    }
    // the strokes across the middle spaces (stems, barlines): a run of ink starting on a pixel (white before it, its
    // first pixel black: not the edit cursor's grey hairline), black but for its last pixel, which the stroke covers
    // in part; its width, all it covers
    let mut strokes: Vec<f64> = vec![];
    for y in [(mids[1] + mids[2]) / 2.0, (mids[2] + mids[3]) / 2.0] {
        let row: Vec<u8> = (0..w).map(|x| pix(x, y as usize)).collect();
        let mut x = 1;
        while x < w - 1 {
            if row[x] < 250 {
                let a = x;
                while x < w && row[x] < 250 { x += 1 }
                let ink = &row[a..x];
                if row[a - 1] == 255 && ink[0] == 0 && ink.len() <= 6 && ink[..ink.len() - 1].iter().all(|&v| v == 0) {
                    strokes.push(ink.iter().map(|&v| f64::from(255 - v) / 255.0).sum());
                }
            }
            x += 1;
        }
    }
    let k = 27.0 / 1.125;                                       // (pixels a mm: 27 a space of 4.5 / 4 mm)
    let (stem, bar) = (0.135 * k, 0.18 * k);                    // (3.24 and 4.32 pixels)
    let (stems, others): (Vec<f64>, Vec<f64>) = strokes.iter().partition(|&&s| (s - stem).abs() < 0.15);
    assert!(gaps.iter().max().unwrap() - gaps.iter().min().unwrap() <= 1 && weights.len() == 1, "the staff lines evenly apart, one weight: {gaps:?} {weights:?}");
    let worst = offs.iter().fold(0f64, |m, o| m.max(o.abs()));
    assert!(!offs.is_empty() && worst <= gaps[0] as f64 * 0.35, "noteheads halfway between their lines: {offs:?}");
    assert!(stems.len() >= 8 && others.iter().all(|&s| (s - bar).abs() < 0.15),
            "stems of {stem:.2} pixels, barlines of {bar:.2}, each from a pixel's edge: {strokes:?}");
}

/// the view in a window of its own titled Score Editor, off the screen (examples/host, which cargo test builds):
/// attached, drawn on the GPU, the wheel, Ctrl+wheel, middle and Alt drags moving it, the rest the window's. It opens
/// a window, so it runs only when asked: cargo test --test drawn_pixels -- --ignored
#[test]
#[ignore = "opens a window and draws on the GPU"]
fn the_view_in_a_window() {
    let _one = alone();
    let deps = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    let Some(host) = [deps.join("../examples/host.exe"), deps.join("../../release/examples/host.exe")].into_iter().find(|p| p.exists()) else {
        println!("(examples/host not built: not run)");
        return;
    };
    let dump = out_dir().join("view.txt");
    std::fs::write(&dump, view_dump()).unwrap();
    let r = std::process::Command::new(&host).arg(&dump).output().expect("examples/host ran");
    let said = String::from_utf8_lossy(&r.stdout);
    let other: Vec<&str> = said.lines().filter(|l| !l.starts_with("PASS")).take(4).collect();
    assert!(r.status.success() && said.matches("PASS").count() >= 10, "attached, drawn on the GPU, panned and zoomed there: {other:?}");
}
