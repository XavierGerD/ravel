//! What each kind of selection looks like, pixel by pixel: a score with a bit of everything (quarters, beamed
//! eighths, a chord, rests, a flag), something selected in it (notes, a chord, bars, barlines, beams, a flag, rests, a
//! slur, a hairpin, a dynamic), the window drawn by this crate's view (view.rs, as Linux's hosts draw it) and cut to
//! the part around what's drawn in the selection's colour, then compared with the picture kept,
//! tests/visual/selections/<name>.png (as visual.rs compares the export's pages: pixels.rs).
//!
//! The editor runs as core/score_ffi's tests run it (their driver, tests/common there); its window is what the view is
//! sent. The fonts are the editor's own and tests/visual/fonts', never the system's: drawn the same on any system.
//! What was drawn, and a picture of where it differs (in red), are left in target/visual/selections/.
//!
//! After a change that's meant to change how a selection looks: `cargo test --test selections -- --ignored bless`
//! keeps what's drawn now (and says what changed); the pictures are then in the commit, for its review.

#[path = "../../../core/score_ffi/tests/common/mod.rs"]
#[allow(unused_imports)]                    // (its macros, for score_ffi's tests)
mod common;
mod pixels;

use std::path::{Path, PathBuf};

use common::draw::{colour, Kind, Op};
use common::edit::*;
use common::*;
use score_linux::fonts::Fonts;
use score_linux::view::State;
use tiny_skia::Pixmap;

/// bar 1: four quarters; bar 2: eight eighths (two beams); bar 3: a chord, a quarter rest, an eighth with its flag and
/// an eighth rest; bar 4: a whole note
fn score() -> Project {
    let mut notes = quarters(0, &[72, 74, 76, 77]);
    notes.extend(line(&[79, 77, 76, 74, 72, 74, 76, 77], 480).into_iter().map(|n| N { s: n.s + 4 * Q, e: n.e + 4 * Q, ..n }));
    notes.extend([72, 76, 79].map(|p| n(8 * Q, 10 * Q, p)));
    notes.push(n(11 * Q, 11 * Q + 480, 79));
    notes.push(n(12 * Q, 16 * Q, 72));
    flute(16.0, &notes)
}
/// the noteheads' places, in reading order: bar 1's 0-3, bar 2's 4-11, the chord's 12-14 (its lowest first), the
/// flagged eighth 15, the whole note 16
const CHORD: usize = 12;
const FLAGGED: usize = 15;
const WHOLE: usize = 16;

/// the score at twice the usual zoom, in a window wide enough for its line of bars
fn session() -> Session {
    let s = edit(score().size(2200.0, 900.0));
    s.set("sp", json!(16));
    s.idle(2);
    assert_eq!((s.space(), s.heads().len()), (16.0, 17), "the zoom, the score's noteheads");
    s
}

fn select_mark(s: &Session, kind: &str, tick: f64) {
    let m = s.marks_of(kind).into_iter().find(|m| m["staff"] == 1 && num(&m["tick"]) == tick)
        .unwrap_or_else(|| panic!("no {kind} at {tick}: {:?}", s.marks_of(kind)));
    s.select_mark(&m);
    assert_eq!(s.picked(), kind, "{kind} at {tick} selected");
}
/// a marking added over the notes i to j (typed with them selected), then it alone selected
fn added(s: &Session, i: usize, j: usize, typed: &str, kind: &str) {
    s.pick_to(i, j);
    s.typed(typed);
    s.keys(&[ESC]);
    let m = s.marks_of(kind).remove(0);
    s.select_mark(&m);
    assert_eq!(s.picked(), kind, "the {kind} added selected");
}
fn notes_lit(s: &Session) { assert!(!s.heads_lit().is_empty(), "the notes selected: their heads lit") }

type Case = (&'static str, fn(&Session));
/// each case: its picture's name, and what it selects in a session of its own
const CASES: &[Case] = &[
    ("note", |s| { s.pick(1); notes_lit(s) }),
    ("notes", |s| { s.pick_to(0, 3); notes_lit(s) }),
    ("beamed_note", |s| { s.pick(6); notes_lit(s) }),
    ("beamed_group", |s| { s.pick_to(4, 7); notes_lit(s) }),
    ("chord_note", |s| { s.pick(CHORD + 1); notes_lit(s) }),
    ("chord", |s| { s.pick_to(CHORD, CHORD + 2); notes_lit(s) }),
    ("flagged_note", |s| { s.pick(FLAGGED); notes_lit(s) }),
    ("whole_note", |s| { s.pick(WHOLE); notes_lit(s) }),
    ("bar", |s| s.select_bars((1, 1), (1, 1))),
    ("bars", |s| s.select_bars((1, 0), (1, 2))),
    ("barline_1", |s| { s.sel(json!({ "op": "barline", "m": 1, "staff": 1 })); assert_eq!(s.st()["sel_barline"]["m"], 1) }),
    ("barline_2", |s| { s.sel(json!({ "op": "barline", "m": 2, "staff": 1 })); assert_eq!(s.st()["sel_barline"]["m"], 2) }),
    // (the beams, the flag, the rests: their own markings, as a click on them takes them)
    ("beam", |s| select_mark(s, "beam", (4 * Q) as f64)),
    ("beam_second", |s| select_mark(s, "beam", (6 * Q) as f64)),
    ("flag", |s| select_mark(s, "flag", (11 * Q) as f64)),
    ("rest_quarter", |s| select_mark(s, "rest", (10 * Q) as f64)),
    ("rest_eighth", |s| select_mark(s, "rest", (11 * Q + 480) as f64)),
    ("slur", |s| added(s, 0, 3, "s", "slur")),
    ("hairpin", |s| added(s, 4, 11, "h", "pin")),
    ("dynamic", |s| { s.pick(0); s.key_menu(CTRL_E, "mf"); s.keys(&[ESC]); select_mark(s, "dyn", 0.0) }),
];

/// what's drawn in the selection's colour: over the score or in it
fn lit(s: &Session) -> Vec<Op> { let sel = colour("sel"); s.ops().into_iter().filter(|o| o.coloured(sel)).collect() }
/// an op's box in the window's pixels, roughly (a glyph: two spaces around its baseline)
fn extent(o: &Op) -> [f64; 4] {
    let min = |v: &[f64]| v.iter().copied().fold(f64::MAX, f64::min);
    let max = |v: &[f64]| v.iter().copied().fold(f64::MIN, f64::max);
    match o.kind {
        Kind::Rect | Kind::Frame => [o.x, o.y, o.x + o.w, o.y + o.h],
        Kind::Line => [o.x.min(o.x2), o.y.min(o.y2), o.x.max(o.x2), o.y.max(o.y2)],
        Kind::Circle => [o.x - o.w, o.y - o.w, o.x + o.w, o.y + o.w],
        Kind::Tri => {
            let (xs, ys): (Vec<f64>, Vec<f64>) = o.pts.chunks(2).map(|p| (p[0], p[1])).unzip();
            [min(&xs), min(&ys), max(&xs), max(&ys)]
        }
        Kind::Text => { let sp = o.size / 4.0; let b = o.base(); [o.x, b - 2.0 * sp, o.x + 2.0 * sp, b + 2.0 * sp] }
    }
}

fn fonts() -> Fonts {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/visual/fonts");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "ttf")).collect();
    files.sort();
    let data: Vec<Vec<u8>> = files.iter().map(|f| std::fs::read(f).unwrap()).collect();
    Fonts::only(&data.iter().map(Vec::as_slice).collect::<Vec<_>>())
}

/// the window as the view draws what it was sent, cut to the part around what's lit (six spaces more each way): RGB
fn drawn(name: &str, s: &Session, fonts: &mut Fonts) -> ((u32, u32), Vec<u8>) {
    s.idle(3);
    let ops = lit(s);
    assert!(!ops.is_empty(), "{name}: nothing drawn in the selection's colour");
    let b = ops.iter().map(extent).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, e| [a[0].min(e[0]), a[1].min(e[1]), a[2].max(e[2]), a[3].max(e[3])]);
    let pad = 6.0 * s.space();
    let (scene, lines, overlay, view, rect, size) = s.win(|w| (w.scene.clone(), w.lines.clone(), w.overlay.clone(), w.view, w.rect, (w.w as u32, w.h as u32)));
    let mut view_state = State::default();
    view_state.set_scene(&scene);
    for (id, text) in &lines { view_state.set_line(*id, text) }
    view_state.set_overlay(&overlay);
    view_state.set_view(view[0], view[1], view[2]);
    let r = if rect[2] > 0 && rect[3] > 0 { rect } else { [0, 0, size.0 as i32, size.1 as i32] };
    view_state.set_rect(r[0], r[1], r[2], r[3]);
    let mut px = Pixmap::new(size.0, size.1).unwrap();
    view_state.paint(&mut px.as_mut(), fonts);
    let (x0, y0) = (((b[0] - pad).max(0.0)).round() as u32, ((b[1] - pad).max(0.0)).round() as u32);
    let (x1, y1) = (((b[2] + pad).round() as u32).min(size.0), ((b[3] + pad).round() as u32).min(size.1));
    assert!(x1 > x0 && y1 > y0, "{name}: what's lit is off the window: {b:?}");
    // (the window's ground is opaque: its pixels as they are, less their alpha)
    let data = px.data();
    let rgb = (y0..y1).flat_map(|y| (x0..x1).flat_map(move |x| { let i = ((y * size.0 + x) * 4) as usize; [data[i], data[i + 1], data[i + 2]] })).collect();
    ((x1 - x0, y1 - y0), rgb)
}

/// each case drawn, and compared with the picture kept (bless: those kept replaced by them)
fn run(bless: bool) {
    let _one = alone();
    let mut fonts = fonts();
    let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/visual/selections");
    let at = pixels::left("selections");
    let (mut failed, mut changed) = (vec![], vec![]);
    for (name, select) in CASES {
        let s = session();
        select(&s);
        let (size, rgb) = drawn(name, &s, &mut fonts);
        let (got, want) = (at.join(format!("{name}.png")), kept.join(format!("{name}.png")));
        pixels::write_png(&got, size, &rgb);
        let was = if want.exists() { pixels::compare(&got, &want, &at.join(format!("{name}-diff.png"))) } else { Some("none kept".into()) };
        if let Some(was) = was { if bless { changed.push(format!("{name}: {was}")) } else { failed.push(format!("{name}: {was}")) } }
    }
    let names: Vec<String> = CASES.iter().map(|c| format!("{}.png", c.0)).collect();
    let stale: Vec<PathBuf> = std::fs::read_dir(&kept).map(|d| d.flatten().map(|e| e.path()).filter(|p| !names.iter().any(|n| p.ends_with(n))).collect()).unwrap_or_default();
    if bless {
        std::fs::create_dir_all(&kept).unwrap();
        for p in &stale { std::fs::remove_file(p).unwrap() }
        for n in &names { std::fs::copy(at.join(n), kept.join(n)).unwrap(); }
        println!("{} pictures kept{}", names.len(), if changed.is_empty() && stale.is_empty() { ", as they were".to_string() } else { format!(": {}; gone: {stale:?}", changed.join("; ")) });
        return
    }
    for p in stale { failed.push(format!("{}: kept, but no case draws it", p.display())) }
    assert!(failed.is_empty(), "the selections aren't drawn as kept (drawn: {}; after a change meant to change them: \
                                cargo test --test selections -- --ignored bless):\n{}", at.display(), failed.join("\n"));
}

#[test]
fn the_selections_as_kept() { run(false) }

/// with nothing selected, nothing's in the selection's colour
#[test]
fn nothing_selected_nothing_lit() {
    let _one = alone();
    let s = session();
    s.idle(3);
    assert!(lit(&s).is_empty(), "{:?}", lit(&s));
}

/// the pictures drawn now kept as expected
#[test]
#[ignore]
fn bless() { run(true) }
