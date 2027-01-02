//! What the tests of pixels share (visual.rs, selections.rs): a picture drawn now against the one kept, pixel by
//! pixel, a picture of where they differ, and where what a run drew is left.

use std::path::{Path, PathBuf};

/// how far a pixel's colour may be from the one kept (of 255 a colour): the edges' smoothing, not what's drawn
pub const CHANNEL: u8 = 32;
/// how many pixels of a picture may differ by more than that
pub const PIXELS: usize = 0;

/// where what a run drew is left: target/visual/<name> (beside the test's own program, target/debug/deps)
pub fn left(name: &str) -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let target = exe.ancestors().nth(3).unwrap_or(Path::new(".")).to_path_buf();
    let d = target.join("visual").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// a PNG's pixels: its size, the bytes of a pixel (1 to 4: grey, grey and alpha, RGB, RGBA) and its bytes
pub fn read_png(path: &Path) -> (u32, u32, usize, Vec<u8>) {
    let mut dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    (info.width, info.height, info.color_type.samples(), buf)
}
/// pixels of `n` bytes as RGB
pub fn rgb(n: usize, px: Vec<u8>) -> Vec<u8> {
    if n == 3 { return px }
    px.chunks(n).flat_map(|p| if n > 2 { [p[0], p[1], p[2]] } else { [p[0]; 3] }).collect()
}
pub fn write_png(path: &Path, (w, h): (u32, u32), rgb: &[u8]) {
    let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgb).unwrap();
}

/// a picture (a page) against the one kept: None when it's the same (within CHANNEL and PIXELS), else what differs, with a
/// picture of it at `diff`: the page faded, where it differs in red
pub fn compare(got: &Path, want: &Path, diff: &Path) -> Option<String> {
    let (gw, gh, gn, g) = read_png(got);
    let (ww, wh, wn, w) = read_png(want);
    if (gw, gh) != (ww, wh) { return Some(format!("{gw} by {gh} pixels, not {ww} by {wh}")) }
    // (the same bytes: the same, at once; else the colours compared, as RGB)
    if gn == wn && g == w { return None }
    let (g, w) = (rgb(gn, g), rgb(wn, w));
    if g == w { return None }
    let by = |a: &[u8], b: &[u8]| a[0].abs_diff(b[0]).max(a[1].abs_diff(b[1])).max(a[2].abs_diff(b[2]));
    let (mut n, mut most) = (0usize, 0u8);
    for (a, b) in g.chunks_exact(3).zip(w.chunks_exact(3)) {
        if a == b { continue }
        let d = by(a, b);
        most = most.max(d);
        if d > CHANNEL { n += 1 }
    }
    if n <= PIXELS { return None }
    let picture: Vec<u8> = g.chunks_exact(3).zip(w.chunks_exact(3))
        .flat_map(|(a, b)| if by(a, b) > CHANNEL { [255, 0, 0] } else { [0, 1, 2].map(|i| 255 - (255 - a[i]) / 4) }).collect();
    write_png(diff, (gw, gh), &picture);
    Some(format!("{n} pixels differ (by up to {most} of 255): {}", diff.display()))
}
