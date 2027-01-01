//! The lyrics typed (lyrics.rs): Ctrl+L on a selected note, each syllable kept with its track as it's typed, a hyphen
//! or an extender on to the next chord (selected), Backspace back through the letters and then the chords, Esc or
//! another key done with one undo step; the verses by Up and Down; the note menu's removing them, every verse's.
use crate::common;
use common::*;

const CTRL_L: i64 = 12;
const BACKSPACE: i64 = 8;

/// six bars of a flute's quarters, the page view
fn session() -> Session {
    let notes: Vec<N> = (0..24).map(|i| n(i * Q, (i + 1) * Q, 72 + (i % 4 % 3) as i32)).collect();
    let s = Session::new(flute(12.0, &notes).setting("page", "1"));
    s.idle(3);
    s
}
/// the lyrics the flute keeps: a line each, its note's place, how it goes on, the text
fn kept(s: &Session) -> String { s.track_data(0, "lyrics") }
/// the undo steps, a layout's left out
fn undone(s: &Session) -> Vec<String> { s.undo().into_iter().filter(|u| u != "layout").collect() }
fn selected(s: &Session) -> Vec<i64> { let mut v: Vec<i64> = s.notes().iter().filter(|n| n.sel).map(|n| n.s).collect(); v.sort(); v }
fn remove(s: &Session) { s.menu(s.heads()[0], "Lyrics>Remove the selected notes' lyrics") }

#[test]
fn typed_syllable_by_syllable() {
    let _one = alone();
    let s = session();
    s.keys(&[CTRL_L]);
    assert!(kept(&s).is_empty() && undone(&s).is_empty(), "Ctrl+L, nothing selected: nothing typed");
    s.click(s.heads()[0]);
    s.keys(&[CTRL_L]);
    s.typed("la");
    let one = selected(&s);
    assert!(kept(&s) == "0\t\tla\n" && undone(&s).is_empty() && one.len() == 1, "la: kept as it's typed, no undo step yet ({:?}, {:?})", kept(&s), undone(&s));
    s.typed("-");
    let two = selected(&s);
    assert!(kept(&s) == "0\t-\tla\n" && two.len() == 1 && two != one, "-: a hyphen after it, on to the next chord, selected");
    s.typed("x");
    s.keys(&[BACKSPACE, BACKSPACE]);
    assert!(kept(&s) == "0\t-\tla\n" && selected(&s) == one, "Backspace: the letter back, then to the chord before ({:?})", kept(&s));
    s.keys(&[BACKSPACE]);
    assert_eq!(kept(&s), "0\t-\tl\n", "...its syllable typed on");
    s.typed("_");
    assert!(kept(&s) == "0\t_\tl\n" && selected(&s) == two, "_: an extender in place of the hyphen ({:?})", kept(&s));
    s.key(ESC);
    assert!(undone(&s) == ["lyrics"] && kept(&s) == "0\t_\tl\n", "Esc: done, one undo step ({:?})", undone(&s));

    s.click(s.heads()[0]);
    s.keys(&[CTRL_L, 'o' as i64, LEFT]);
    assert!(undone(&s).last().map(String::as_str) == Some("lyrics") && kept(&s) == "0\t_\tlo\n", "another key: done, the key as usual");
    s.typed("n");
    assert_eq!(kept(&s), "0\t_\tlo\n", "...a letter after that isn't a syllable's");
    s.key(ESC);
    s.click(s.heads()[0]);
    remove(&s);
    assert!(kept(&s).is_empty() && undone(&s).last().map(String::as_str) == Some("remove lyrics"), "the selected notes' lyrics removed: one undo step");
}

#[test]
fn more_verses() {
    let _one = alone();
    let s = session();
    s.click(s.heads()[0]);
    s.keys(&[CTRL_L]);
    s.typed("la-lo");
    let two = selected(&s);
    s.keys(&[UP]);
    assert!(kept(&s) == "0\t-\tla\n1\t\tlo\n" && selected(&s) == two, "Up in the first verse: nothing ({:?})", kept(&s));
    s.key(ESC);
    s.click(s.heads()[0]);
    s.keys(&[CTRL_L, DOWN, DOWN]);
    s.typed("mi_ma");
    assert!(kept(&s) == "0\t-\tla\n0\t_2\tmi\n1\t\tlo\n1\t2\tma\n" && selected(&s) == two, "Down: the second verse's (no third yet), note to note ({:?})", kept(&s));
    s.keys(&[UP]);
    s.typed("w");
    assert_eq!(kept(&s), "0\t-\tla\n0\t_2\tmi\n1\t2\tma\n1\t\tlow\n", "Up: the first verse's at the same note, typed on");
    s.keys(&[DOWN, BACKSPACE, BACKSPACE, BACKSPACE]);
    s.typed("s");
    let mut lines: Vec<String> = kept(&s).lines().map(String::from).collect();
    lines.sort();
    assert_eq!(lines, ["0\t-\tla", "0\t_2\tmis", "1\t\tlow"], "Backspace on an empty syllable: the note before, in the same verse");
    s.key(ESC);
    assert_eq!(undone(&s), ["lyrics", "lyrics"], "one undo step for each time it was typed");
    s.click(s.heads()[0]);
    remove(&s);
    assert_eq!(kept(&s), "1\t\tlow\n", "a note's lyrics removed: every verse's, the other notes' kept");
}
