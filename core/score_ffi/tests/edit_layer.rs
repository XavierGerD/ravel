//! What's written and what plays: the MIDI changed elsewhere, spellings, slurs and legato, ties.
use crate::common;
use common::draw::{Kind, Op};
use common::edit::*;
use common::*;

fn of(v: Vec<(i64, i64, i32, bool)>, p: i32) -> Vec<(i64, i64, i32, bool)> { v.into_iter().filter(|n| n.2 == p).collect() }
/// the faint bars where notes that differ really play
fn play_bars(s: &Session) -> Vec<Op> { s.ops().into_iter().filter(|o| o.is(Kind::Rect) && o.coloured([0.86, 0.12, 0.1]) && near(o.c[3], 0.3)).collect() }

both! {
fn a_layer_from_the_midi() {
    let p = scale();
    let s = edit(p);
    let l = s.clip_data(0, 0, "layer");
    assert!(l.starts_with("v1 0:72:960:96 960:74:960:96") && l.split(' ').count() == 9, "{l}");
}

fn played_otherwise_than_written() {
    let s = edit_pushed(scale());
    s.note_menu(1, "Articulation>Staccato");
    assert_eq!((s.midi_at(960), of(s.layered(0), 74)), (vec![(480, 74)], vec![(960, 960, 74, false)]), "staccato: no difference");
    s.piano_roll(0, |n| n[1].e = 1300);
    assert_eq!(of(s.layered(0), 74), [(960, 960, 74, true)], "tweaked in the piano roll: the score as it was, and differs");
    drop(s);

    let s = edit_pushed(scale());
    s.piano_roll(0, |n| (n[1].s, n[1].e) = (990, 1710));     // (30 ticks late, 3/4 of its length)
    s.pick(1);
    s.typed_with("6", ALT);
    assert_eq!((of(s.layered(0), 74), s.midi_at(990)), (vec![(960, 1920, 74, true)], vec![(1440, 74)]), "a half note: played late, 3/4 of it, still");
    assert_eq!(play_bars(&s).len(), 0);
    s.tab_menu("midi", "Differences");
    s.idle(2);
    assert_eq!(play_bars(&s).len(), 1, "Differences: a faint bar where it plays");
    s.tab_menu("midi", "Differences");
    s.keys(&[ESC]);
    s.click(s.bar_point_at(1, 0.98, 1, 2.0));
    assert_eq!(s.boxes().len(), 1);
    s.keys(&[COPY]);
    s.click(s.bar_point_at(3, 0.8, 1, 2.0));
    s.keys(&[PASTE]);
    let got: Vec<_> = s.layered(0).into_iter().filter(|n| n.0 >= 7680).take(2).collect();
    assert_eq!(got, [(7680, 960, 72, false), (8640, 1920, 74, true)], "bar 1 in bar 3: written as there");
    assert_eq!(s.midi_at(8670), [(1440, 74)], "played as there");
}

fn spellings() {
    // (1 to 4...: how it's kept; -1: none)
    let spell = |s: &Session, at: i64, p: i32| list(&{ s.idle(1); ask(unsafe { score_ffi::ScoreCore_SourceNotes(s.track(0).0) }, "ScoreCore_SourceNotes") }).iter()
        .find(|n| num(&n["s"]).round() as i64 == at && n["p"] == p).map(|n| n["spell"].as_f64().map_or(-1, |v| v as i64)).unwrap_or_else(|| panic!("no note {p} at {at}"));
    let s = edit(scale());
    s.note_menu(4, "Respell (enharmonic)");
    let step = spell(&s, 3840, 79);
    assert_ne!(step, -1);
    s.piano_roll(0, |n| n[4].s = 3850);
    assert_eq!(spell(&s, 3840, 79), step, "nudged 10 ticks in the piano roll: kept");
    drop(s);
    let with = |kept: &str| { let mut p = scale(); p.tracks[0].items[0] = p.tracks[0].items[0].clone().data("spell", kept); edit(p) };
    let s = with("3865:79:3 5800:81:4 1000:74:2");
    assert_eq!([(3840, 79), (4800, 81), (960, 74)].map(|(t, p)| spell(&s, t, p)), [3, -1, 2], "25 and 40 ticks off: still theirs; a beat off: no");
    drop(s);
    assert_eq!(spell(&with("3940:79:3"), 3840, 79), -1, "100 ticks off: no");
}

fn slurs() {
    let s = edit(scale());
    s.pick_to(0, 1);
    s.typed("s");
    s.pick_to(2, 3);
    s.typed("s");
    // (the second on 10 ms before note 3, the first off a tick before that)
    assert_eq!(s.slurs(0), [(0, 1900), (1901, 3839)], "two side by side stay two");
    drop(s);
    let s = edit(scale());
    s.pick(1);
    s.typed("s");
    assert_eq!(s.slurs(0), [(941, 2879)], "on one note: to the next");
    s.typed("s");
    assert_eq!(s.slurs(0), [], "again: off");
    s.pick_to(1, 2);
    s.typed("s");
    s.typed("s");
    assert_eq!((s.slurs(0), s.played(0)[2].1), (vec![], 2880), "over two, taken away again");
    drop(s);
    let mut notes = quarters(0, &SCALE);
    notes[1].e -= Q / 2;
    let s = edit(flute(8.0, &notes));
    s.pick(1);
    s.typed("s");
    let l = s.slurs(0);
    assert!(l.len() == 1 && l[0].1 < 1440, "a rest after the note: not over it: {l:?}");
    drop(s);
    let s = edit(flute(8.0, &quarters(0, &[72, 74, 76, 77, 79, 81, 83, 84, 83, 81, 79, 77, 76, 74, 72, 74])));
    s.pick_to(0, 15);
    s.typed("s");
    s.keys(&[ESC]);
    assert!(s.slurs(0).len() == 1 && !s.texts().iter().any(|o| o.s == "legato"), "over 4 bars: a slur still");
}

fn legato_said_in_words() {
    // (9 bars of legato, a pizz. inside)
    let mut p = flute(20.0, &run_of(0, 40, |i| 72 + (i + 1) % 5));
    p.tracks[0].items[0].ccs = vec![cc(1, 19, 1), cc(36 * Q - 1, 19, 0), cc(6 * Q - 1, 18, 12)];
    let s = edit(p);
    let word = |t: &str| s.texts().into_iter().filter(|o| o.s == t).collect::<Vec<_>>();
    let l = word("legato");
    assert_eq!((l.len(), word("pizz.").len()), (1, 1));
    let row = l[0].base();
    let dashes = || s.score_ops().iter().filter(|o| o.is(Kind::Rect) && o.h <= 2.0 && (3.0..=9.0).contains(&o.w) && (o.y - row).abs() < 25.0).count();
    assert!(dashes() > 3, "{}", dashes());
    let z = &word("pizz.")[0];
    s.click((z.x + 4.0, z.y + 8.0));
    s.keys(&[DELETE]);
    assert_eq!((s.lane(0, 18).len(), s.lane(0, 19).len()), (0, 2), "the pizz. among its dashes: itself alone");
    let l = &word("legato")[0];
    s.click((l.x + 6.0, l.base() - 3.0));
    s.keys(&[DELETE]);
    assert_eq!((s.lane(0, 19).len(), word("legato").len(), dashes()), (0, 0, 0), "deleted: its dashes too");
}

fn one_note_of_each_chord() {
    let chords = |sel: bool| {
        let mut v = vec![];
        for (i, ps) in [&[72, 76, 79][..], &[74, 77, 81], &[72, 77]].iter().enumerate() { for &p in *ps { v.push(N { sel, ..n(i as i64 * Q, (i as i64 + 1) * Q, p) }) } }
        v.push(n(3 * Q, 4 * Q, 79));
        edit(flute(4.0, &v))
    };
    let sel = |s: &Session| { let mut v: Vec<(i64, i32)> = s.notes().iter().filter(|n| n.sel).map(|n| (n.s, n.p)).collect(); v.sort(); v };
    let after = |k: &str| { let s = chords(true); s.idle(2); s.typed_with(k, CTRL | SHIFT); sel(&s) };
    assert_eq!(after("2"), [(0, 76), (960, 77), (1920, 72)], "the second from the top");
    assert_eq!(after("3"), [(0, 72), (960, 74)], "the third: a chord of two has none");
    // a bar selected: no longer, so an edit after it is those notes' alone
    let s = chords(false);
    s.click(s.bar_point_at(1, 0.98, 1, 2.0));
    assert_eq!(s.selected(0).len(), 9);
    s.typed_with("2", CTRL | SHIFT);
    s.idle(3);
    s.typed_with("4", ALT);
    assert_eq!(sel(&s), [(0, 76), (960, 77), (1920, 72)]);
    assert_eq!(s.played(0).iter().filter(|n| n.1 - n.0 == 480).map(|n| (n.0, n.2)).collect::<Vec<_>>(), [(0, 76), (960, 77), (1920, 72)]);
}
}
