//! The export's pages as PNG files (Score tab > Export, PNG): the core's drawing list (score_core's export.rs, in
//! points) drawn on white in software, as the view draws (paint.rs), at the dpi asked for, and written as macOS's
//! score_export.m writes them: the file asked for when there's one page, else <file>-1.png, <file>-2.png... No PDF
//! here: ScoreEditor_ExportFormats says png alone (api.rs).

use std::path::Path;

use score_scene::format::{parse_list, ListPage};
use tiny_skia::{Color, Pixmap, Transform};

use crate::fonts::Fonts;
use crate::paint::draw_ops;

/// the dpi when none is asked for (the editor asks for 300)
const DPI: f64 = 300.0;
/// the most pixels a page is drawn with (a gigabyte of them): a dpi too high for the page fails, not the host
const MOST: f64 = 250e6;

fn dpi_or(dpi: f64) -> f64 { if dpi > 0.0 && dpi.is_finite() { dpi } else { DPI } }

/// the drawing list read: its pages (score_scene's parse_list, by the metrics the core wrote its music text with)
pub fn pages(list: &str) -> Vec<ListPage> { parse_list(list, score_core::export::metrics) }

/// a page drawn on white at `dpi`, with no snapping to pixels (as printed); None: it's too big, or has no size
pub fn picture(page: &ListPage, dpi: f64, fonts: &mut Fonts) -> Option<Pixmap> {
    let k = dpi_or(dpi) / 72.0;
    let (w, h) = ((page.w as f64 * k).ceil(), (page.h as f64 * k).ceil());
    if !(w >= 1.0 && h >= 1.0 && w * h <= MOST) { return None }
    let mut px = Pixmap::new(w as u32, h as u32)?;
    px.fill(Color::WHITE);
    draw_ops(&mut px.as_mut(), fonts, &page.ops, Transform::from_scale(k as f32, k as f32), None, None);
    Some(px)
}

/// a page's picture written as a PNG: its pixels as drawn (RGBA, opaque), its dpi with it (pHYs), as macOS writes its own
pub fn write_png(px: &Pixmap, path: &Path, dpi: f64) -> Result<(), String> {
    let said = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let file = std::fs::File::create(path).map_err(|e| said(&e))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), px.width(), px.height());
    // (its pixels as drawn: opaque, over white, so premultiplied RGBA is RGBA as it is)
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let per_metre = (dpi_or(dpi) / 0.0254).round() as u32;
    enc.set_pixel_dims(Some(png::PixelDimensions { xppu: per_metre, yppu: per_metre, unit: png::Unit::Meter }));
    let mut w = enc.write_header().map_err(|e| said(&e))?;
    w.write_image_data(px.data()).map_err(|e| said(&e))?;
    w.finish().map_err(|e| said(&e))
}

/// where each of `n` pages goes: `out` for one, else out without its extension, then -1.png, -2.png...
pub fn files(out: &str, n: usize) -> Vec<String> {
    if n == 1 { return vec![out.to_string()] }
    let bare = Path::new(out).with_extension("");
    (1..=n).map(|i| format!("{}-{i}.png", bare.display())).collect()
}

/// The list's pages written as PNG files at `dpi` (fmt "png": no other is written here): how many were, in order
/// (0: none could be; the rest not written after one that couldn't be)
pub fn write(list: &str, out: &str, fmt: &str, dpi: f64, fonts: &mut Fonts) -> usize {
    if fmt != "png" { return 0 }
    let pages = pages(list);
    let mut n = 0;
    for (page, file) in pages.iter().zip(files(out, pages.len())) {
        let Some(px) = picture(page, dpi, fonts) else { break };
        if write_png(&px, Path::new(&file), dpi).is_err() { break }
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a PNG read back: its size, its dpi, its RGBA pixels
    fn read(path: &str) -> (u32, u32, f64, Vec<u8>) {
        let mut r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap())).read_info().unwrap();
        let dims = r.info().pixel_dims.unwrap();
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        let info = r.next_frame(&mut buf).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        (info.width, info.height, dims.xppu as f64 * 0.0254, buf[..info.buffer_size()].to_vec())
    }

    #[test]
    fn the_files_named() {
        assert_eq!(files("/x/Score.png", 1), ["/x/Score.png"]);
        assert_eq!(files("/x/Score.png", 2), ["/x/Score-1.png", "/x/Score-2.png"]);
        assert_eq!(files("/x.y/Score 1.2.png", 2)[1], "/x.y/Score 1.2-2.png", "only the extension taken off");
    }

    #[test]
    fn the_pages_written() {
        let dir = std::env::temp_dir().join(format!("score_linux_export_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("score.png");
        let out = out.to_str().unwrap();
        // (two pages of 72 by 36 points: at 100 dpi, 100 by 50 pixels; a black square an inch from the top left)
        let list = "P 72 36\nC 0 0 0 1\nR 36 18 18 18\nE Leland 8 0 0 10 20 ee8190\nP 72 36\nC 1 0 0 1\nR 0 0 36 36\n";
        let mut fonts = Fonts::new(false);
        assert_eq!(write(list, out, "pdf", 100.0, &mut fonts), 0, "no PDF here");
        assert_eq!(write(list, out, "png", 100.0, &mut fonts), 2);
        let first = files(out, 2);
        let (w, h, dpi, px) = read(&first[0]);
        assert_eq!((w, h), (100, 50));
        assert!((dpi - 100.0).abs() < 0.1, "its dpi: {dpi}");
        let at = |x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; [px[i], px[i + 1], px[i + 2], px[i + 3]] };
        assert_eq!((at(5, 5), at(60, 35)), ([255; 4], [0, 0, 0, 255]), "white, the square: opaque");
        let (_, _, _, px) = read(&first[1]);
        assert_eq!(&px[..4], [255, 0, 0, 255], "the second page, red");
        assert!(!std::path::Path::new(out).exists(), "two pages: each its own file");
        let one = dir.join("one.png");
        assert_eq!(write("P 72 36\nR 0 0 1 1\n", one.to_str().unwrap(), "png", 0.0, &mut fonts), 1);
        assert_eq!(read(one.to_str().unwrap()).0, 300, "one page: the file asked for, at 300 dpi when none is asked");
        assert_eq!(write("P 0 0\n", out, "png", 100.0, &mut fonts), 0, "a page of no size");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
