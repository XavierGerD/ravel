//! The pieces of a tied note edited one at a time: the piece gets the value it's given, every other piece keeps
//! the one it had. Ravel never works out by itself how a tied note is written (a quarter tied to a 16th is not
//! a dotted quarter, nor a dotted 8th and an 8th): each permutation of a tied note (two pieces or three, on
//! the beat, off it, over a barline, of mixed values), of which piece is edited and of the value it's given
//! (shorter, the same, longer within the note, to its end, past it), and each edit (a value, a dot, two,
//! delete, untie, the whole note's value).
use crate::common;
use common::edit::*;
use common::*;
use serde_json::json;

const D5: i32 = 74;
const BAR: i64 = 4 * Q;
/// (tick, length) of each piece of a note
type Pieces = Vec<(i64, i64)>;

/// the tied notes edited: where each of its pieces starts, its value
fn shapes() -> Vec<(&'static str, Pieces)> {
    vec![
        ("two quarters on the beat", vec![(0, Q), (Q, Q)]),
        ("two quarters over beat 2, from the and of 1", vec![(Q / 2, Q), (3 * Q / 2, Q)]),
        ("two quarters from the second 16th", vec![(Q / 4, Q), (5 * Q / 4, Q)]),
        ("three quarters from the second 16th", vec![(Q / 4, Q), (5 * Q / 4, Q), (9 * Q / 4, Q)]),
        ("a dotted quarter tied to an 8th", vec![(0, 3 * Q / 2), (3 * Q / 2, Q / 2)]),
        ("an 8th tied to a half, over the beat", vec![(Q, Q / 2), (3 * Q / 2, 2 * Q)]),
        ("a quarter on beat 4 tied over the barline", vec![(3 * Q, Q), (4 * Q, Q)]),
        ("a half on beat 3 over the barline to a quarter, then an 8th", vec![(2 * Q, 2 * Q), (4 * Q, Q), (5 * Q, Q / 2)]),
    ]
}
/// the values given (Alt+1 to 7: a 64th to a whole note)
const KEYS: [(&str, i64); 5] = [("1", Q / 16), ("3", Q / 4), ("4", Q / 2), ("5", Q), ("6", 2 * Q)];

/// the values a head can have: plain, dotted, double-dotted
fn one_value(d: i64) -> bool {
    (0..7).map(|k| 4 * Q >> k).any(|v| d == v || d * 2 == v * 3 || d * 4 == v * 7)
}
/// a span as it must be written: one value, but at a barline (None: not one value even so, the layout's to
/// write as it can; such a case isn't checked)
fn written_as(a: i64, d: i64) -> Option<Pieces> {
    let (mut a, e, mut out) = (a, a + d, vec![]);
    while a < e {
        let b = ((a / BAR + 1) * BAR).min(e);
        if !one_value(b - a) { return None }
        out.push((a, b - a));
        a = b;
    }
    Some(out)
}
fn all_written(p: &[(i64, i64)]) -> Option<Pieces> {
    let mut out = vec![];
    for &(a, d) in p { out.extend(written_as(a, d)?) }
    Some(out)
}

/// the score: a C5 up to the tied D5 (none when it starts the bar), the D5's pieces as notes of their own, then
/// an E5 and a G5 a quarter each; the D5's tied piece by piece (Enter on its last head)
fn tied(p: &[(i64, i64)]) -> Session {
    let end = p.last().map_or(0, |l| l.0 + l.1);
    let mut notes = vec![];
    if p[0].0 > 0 { notes.push(n(0, p[0].0, 72)) }
    notes.extend(p.iter().map(|&(a, d)| n(a, a + d, D5)));
    notes.extend([n(end, end + Q, 76), n(end + Q, end + 2 * Q, 79)]);
    let s = edit(flute(16.0, &notes));
    for &(a, _) in &p[..p.len() - 1] {
        s.pick(head_at(&s, a));
        s.keys(&[ENTER]);
    }
    assert_eq!(played(&s, D5), [(p[0].0, end)], "one note");
    assert_eq!(heads(&s, D5), all_written(p).unwrap(), "tied, each piece as it was");
    s
}

/// every head drawn, from the left: (tick, value with its dots, pitch)
fn all_heads(s: &Session) -> Vec<(i64, i64, i64)> {
    let all: Vec<i64> = (1..=s.heads().len() as i64).collect();
    let mut v: Vec<(i64, i64, i64)> = s.hits(&json!(all)).iter()
        .map(|h| (num(&h["ev"]["tick"]) as i64, num(&h["ev"]["dur"]) as i64, num(&h["note"]["pitch"]) as i64)).collect();
    v.sort();
    v
}
/// a pitch's heads, from the left: (tick, value with its dots)
fn heads(s: &Session, p: i32) -> Pieces { all_heads(s).into_iter().filter(|h| h.2 == p as i64).map(|h| (h.0, h.1)).collect() }
/// which head (from the left) is at a tick
fn head_at(s: &Session, tick: i64) -> usize { all_heads(s).iter().position(|h| h.0 == tick).unwrap_or_else(|| panic!("no head at {tick}")) }
/// a pitch as played: (start, end)
fn played(s: &Session, p: i32) -> Pieces { s.played(0).iter().filter(|n| n.2 == p).map(|n| (n.0, n.1)).collect() }

/// what's after a value for piece k ending at e: the pieces as written, the D5 as played (one note, or two:
/// the rest of the tie where it was)
fn given(p: &[(i64, i64)], k: usize, e: i64) -> (Pieces, Pieces) {
    let (s, end) = (p[k].0, p[p.len() - 1].0 + p[p.len() - 1].1);
    let mut w: Pieces = p[..k].to_vec();
    w.push((s, e - s));
    if k + 1 < p.len() && e < p[k + 1].0 {
        w.extend(&p[k + 1..]);
        return (w, vec![(p[0].0, e), (p[k + 1].0, end)]);
    }
    for &(a, d) in &p[k + 1..] {                                  // (taken over: gone, or from where it ends)
        if a + d > e { w.push((a.max(e), a + d - a.max(e))) }
    }
    let stop = if k + 1 == p.len() { e } else { e.max(end) };
    (w, vec![(p[0].0, stop)])
}
/// the E5 and G5 after the note as played once the D5 ends at e: one ending before it gone, one ending after it
/// from there on
fn after_it(p: &[(i64, i64)], e: i64) -> Vec<(i32, Pieces)> {
    let end = p[p.len() - 1].0 + p[p.len() - 1].1;
    [(76, end), (79, end + Q)].iter().map(|&(pitch, a)| {
        let b = a + Q;
        (pitch, if b <= e { vec![] } else { vec![(a.max(e), b)] })
    }).collect()
}

/// the checks of an edit: the D5's heads as written, the D5 as played, the notes after it
fn check(s: &Session, what: &str, w: Option<Pieces>, midi: &[(i64, i64)], next: &[(i32, Pieces)]) {
    if let Some(w) = w { assert_eq!(heads(s, D5), w, "{what}: as written") }
    assert_eq!(played(s, D5), midi, "{what}: as played");
    for (pitch, at) in next { assert_eq!(&played(s, *pitch), at, "{what}: {pitch} after it") }
}

both! {
fn a_quarter_tied_to_a_16th_is_not_a_dotted_quarter() {
    // (the second of two quarters tied over beat 2 made a 16th: the first stays a quarter)
    let s = tied(&[(Q / 2, Q), (3 * Q / 2, Q)]);
    s.pick(head_at(&s, 3 * Q / 2));
    s.typed_with("3", ALT);
    assert_eq!(heads(&s, D5), [(Q / 2, Q), (3 * Q / 2, Q / 4)]);
    assert_eq!(played(&s, D5), [(Q / 2, 7 * Q / 4)]);
}

fn each_piece_given_each_value() {
    let mut checked = 0;
    for (shape, p) in shapes() {
        for k in 0..p.len() {
            for (key, v) in KEYS {
                let s = tied(&p);
                s.pick(head_at(&s, p[k].0));
                s.typed_with(key, ALT);
                let e = p[k].0 + v;
                let (w, midi) = given(&p, k, e);
                let w = all_written(&w);
                checked += w.is_some() as i32;
                check(&s, &format!("{shape}, piece {k} made {v} long"), w, &midi, &after_it(&p, e));
            }
        }
    }
    assert!(checked >= 60, "{checked} written as checked");
}

fn each_piece_dotted_and_double_dotted() {
    for (shape, p) in shapes() {
        for k in 0..p.len() {
            let (a, d) = p[k];
            if !(0..7).any(|j| d == 4 * Q >> j) { continue }      // (a dotted piece dotted again: double-dotted)
            let s = tied(&p);
            s.pick(head_at(&s, a));
            s.typed(".");
            let (w, midi) = given(&p, k, a + d * 3 / 2);
            check(&s, &format!("{shape}, piece {k} dotted"), all_written(&w), &midi, &after_it(&p, a + d * 3 / 2));
            assert_eq!(s.heads_lit().len(), 1, "{shape}: the piece still selected on its own");
            if written_as(a, d * 3 / 2).is_none_or(|w| w.len() > 1) { continue }   // (over a barline: two heads, the second dot the first one's)
            s.typed(".");
            let (w, midi) = given(&p, k, a + d * 7 / 4);
            check(&s, &format!("{shape}, piece {k} double-dotted"), all_written(&w), &midi, &after_it(&p, a + d * 7 / 4));
        }
    }
}

fn each_piece_deleted() {
    for (shape, p) in shapes() {
        for k in 0..p.len() {
            let s = tied(&p);
            s.pick(head_at(&s, p[k].0));
            s.keys(&[DELETE]);
            let w: Pieces = p.iter().enumerate().filter(|&(j, _)| j != k).map(|(_, &x)| x).collect();
            let end = p[p.len() - 1].0 + p[p.len() - 1].1;
            let mut midi = vec![];
            if k > 0 { midi.push((p[0].0, p[k].0)) }
            if k + 1 < p.len() { midi.push((p[k + 1].0, end)) }
            check(&s, &format!("{shape}, piece {k} deleted"), all_written(&w), &midi, &after_it(&p, 0));
        }
    }
}

fn each_tie_untied() {
    for (shape, p) in shapes() {
        for k in 0..p.len() - 1 {
            let s = tied(&p);
            s.pick(head_at(&s, p[k].0));
            s.keys(&[ENTER]);
            let end = p[p.len() - 1].0 + p[p.len() - 1].1;
            check(&s, &format!("{shape}, untied after piece {k}"), all_written(&p), &[(p[0].0, p[k + 1].0), (p[k + 1].0, end)], &after_it(&p, 0));
            // (and tied again: as it was)
            s.pick(head_at(&s, p[k].0));
            s.keys(&[ENTER]);
            check(&s, &format!("{shape}, tied again after piece {k}"), all_written(&p), &[(p[0].0, end)], &after_it(&p, 0));
        }
    }
}

fn the_whole_note_given_a_value() {
    for (shape, p) in shapes() {
        for (key, v) in KEYS {
            let s = tied(&p);
            s.pick_to(head_at(&s, p[0].0), head_at(&s, p[p.len() - 1].0));
            assert_eq!(s.heads_lit().len(), p.len(), "{shape}: the note whole");
            s.typed_with(key, ALT);
            let e = p[0].0 + v;
            check(&s, &format!("{shape}, the note made {v} long"), written_as(p[0].0, v), &[(p[0].0, e)], &after_it(&p, e));
        }
    }
}
}
