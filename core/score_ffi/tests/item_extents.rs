//! A MIDI item made longer keeps its notes where they were (found 2026-12-01 in a user's project): its items start on
//! a tempo change where the time map gives a hair under the beat (7.99999999999937 for 8), and an item made longer
//! from there began its MIDI a tick earlier, its notes on the first tick out of the score. R on the item's bar, a paste
//! into the bar after it, a note written after it: each makes the item longer, its MIDI where it was.
use crate::common;
use common::edit::*;
use common::*;

/// the user's tempo map, and its horn's item: a bar at 120 from beat 8 (bar 3), a chord on its first tick; the
/// violins' empty item goes on, so the score has bars after the horn's
fn menutheme(offs: f64) -> Project {
    let bpm = [46.9383078816, 75.6079865153, 87.1836535367, 80.2468177139, 82.7916623545, 83.0821789728, 83.0821789728, 83.0821789728, 120.0];
    let at = [0.0, 1.278273604395, 2.071840564253, 2.760042968787, 3.507736169705, 4.232446826475, 4.954623359901, 5.676799893326, 6.398976426751];
    let markers: Vec<Mk> = at.iter().zip(bpm).enumerate().map(|(i, (&t, b))| if i == 0 { mk(t, b, 4, 4) } else { mk(t, b, 0, 0) }).collect();
    let horn = Item { offs, ..item(6.39897642675101, 2.0, &[n(0, 4 * Q, 65), n(0, 4 * Q, 69)]) };
    project(vec![track("Horn", vec![horn]), track("Violins", vec![item(0.0, 20.0, &[])])]).markers(&markers)
}
fn session(offs: f64) -> Session { let s = Session::new(menutheme(offs)); s.idle(2); s }
fn bar(s: &Session, m: usize) -> P { s.bar_point_at(m, 0.8, 1, 2.0) }
/// what the score reads: (tick, length, pitch)
fn shown(s: &Session) -> Vec<(i64, i64, i32)> { s.layered(0).iter().map(|n| (n.0, n.1, n.2)).collect() }
/// the item's MIDI: (tick, pitch); its start offset in ticks, its length
fn midi(s: &Session) -> (Vec<(i64, i32)>, f64, f64) {
    let mut notes: Vec<(i64, i32)> = s.notes().iter().map(|n| (n.s, n.p)).collect();
    notes.sort();
    let it = s.h.items(s.track(0)).unwrap()[0];
    let offs = s.h.clip_value(it.take.unwrap().0, "D_STARTOFFS").unwrap();
    (notes, ((s.h.time_qn(it.pos).unwrap() - s.h.time_qn(it.pos - offs).unwrap()) * Q as f64 * 1e6).round() / 1e6, it.len)
}
const CHORD3: [(i64, i64, i32); 2] = [(7680, 3840, 65), (7680, 3840, 69)];
const CHORD4: [(i64, i64, i32); 2] = [(11520, 3840, 65), (11520, 3840, 69)];
const BOTH: [(i64, i32); 4] = [(0, 65), (0, 69), (3840, 65), (3840, 69)];

#[test]
fn an_item_made_longer_keeps_its_midi_where_it_was() {
    let _one = alone();
    let s = session(0.0);
    assert_eq!(shown(&s), CHORD3, "the chord in bar 3 (beat 8), though its item's start is a hair under it");
    s.click(bar(&s, 3));
    s.typed("r");
    assert_eq!(shown(&s), [CHORD3, CHORD4].concat(), "R on the item's bar: bar 4 a copy, bar 3 still there");
    let (notes, offs, len) = midi(&s);
    assert!(notes == BOTH && offs == 0.0 && near(len, 4.0), "the item a bar longer, no start offset, the copy on tick 3840: {notes:?} {offs} {len}");
    drop(s);
    let s = session(0.0);
    s.click(bar(&s, 3));
    s.keys(&[COPY]);
    s.click(bar(&s, 4));
    s.keys(&[PASTE]);
    assert_eq!((shown(&s), midi(&s).0, midi(&s).1), ([CHORD3, CHORD4].concat(), BOTH.to_vec(), 0.0), "pasted into the bar after it");
    drop(s);
    // (note input from the chord: C, a quarter, in bar 4)
    let s = session(0.0);
    s.click(s.heads()[0]);
    s.typed("n");
    s.typed("c");
    s.keys(&[ESC]);
    let got = shown(&s);
    assert!(got[..2] == CHORD3 && got[2..].iter().map(|n| (n.0, n.2)).eq([(11520, 72)]), "a note written in the bar after it: {got:?}");
    let (notes, offs, _) = midi(&s);
    assert!(notes[..2] == BOTH[..2] && notes[2..].iter().map(|n| n.0).eq([3840]) && offs == 0.0, "{notes:?} {offs}");
}

#[test]
fn an_item_already_a_tick_into_its_midi() {
    let _one = alone();
    let s = session(7.99999999999937 - 7679.0 / 960.0);
    s.click(bar(&s, 3));
    s.typed("r");
    let (notes, offs, _) = midi(&s);
    assert!(offs == 1.0 && notes[..2] == BOTH[..2], "made longer: still that tick, its MIDI not moved again: {notes:?} {offs}");
}
