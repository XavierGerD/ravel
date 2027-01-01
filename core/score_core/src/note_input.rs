//! Note input's grid and pitches (was Score Editor.lua's note_at, snap_step and the like):
//! the grid the mouse and the caret snap to, the length of the value being entered (its dots, a
//! tuplet's grid), a letter's pitch, and where a note entered at the mouse goes, with its ghost (its
//! head, its dots' space, its ledger lines, its name), on the editor's state and the score laid out
//! now. What puts the notes in: input_acts.rs.

use crate::drums::{glyph_of, DrumMap};
use crate::editor::Editor;
use crate::layout::{self, Layout, StaffInfo};
use crate::theory::{self, STEP_PC, TPQ};
use crate::util::{idiv, imod};

const STEP_NAME: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];

/// the value being entered: its length in ticks, dots (0-2), tuplet (3, 5, 6, 7; 0 none)
struct Val { dur: i64, dots: i64, tuplet: i64 }
fn of_editor(ed: &Editor) -> Val { Val { dur: ed.dur as i64, dots: ed.dots as i64, tuplet: ed.tuplet.unwrap_or(0.0) as i64 } }
/// a tuplet of n in the time of 2 (3), 4 (5-7) or 8 (M.tuplet_normal)
fn normal(n: i64) -> i64 { if n < 4 { 2 } else if n < 8 { 4 } else { 8 } }

/// the grid the mouse and the caret snap to (snap_step): the value split by its dots, a quarter at
/// most and a 24th at least; in a tuplet its unit (a float, as the Lua's)
fn step(v: &Val) -> f64 {
    let sub = if v.dots == 2 { 4 } else if v.dots == 1 { 2 } else { 1 };
    let m = TPQ.min(idiv(v.dur, sub));
    if v.tuplet != 0 {
        let g = (m * normal(v.tuplet)) as f64 / v.tuplet as f64;
        return g.max(TPQ as f64 / 24.0);
    }
    (TPQ / 24).max(m) as f64
}
/// a tick on the grid (snap)
fn snap(v: &Val, tick: f64) -> i64 {
    let g = step(v);
    ((tick / g + 0.5).floor() * g + 0.5).floor() as i64
}
/// the value's length in ticks (current_dur): dotted, and in a tuplet from `tick` the length that
/// ends on the tuplet's grid (a group adds up to its beats exactly), else rounded
fn dur(v: &Val, tick: Option<i64>) -> i64 {
    let d = match v.dots { 2 => idiv(v.dur * 7, 4), 1 => idiv(v.dur * 3, 2), _ => v.dur };
    if v.tuplet == 0 { return d }
    let exact = (d * normal(v.tuplet)) as f64 / v.tuplet as f64;
    let Some(t) = tick else { return (exact + 0.5).floor() as i64 };
    let (g, q0) = (TPQ as f64 / v.tuplet as f64, t - imod(t, TPQ));
    (q0 as f64 + (((t - q0) as f64 + exact) / g + 0.5).floor() * g + 0.5).floor() as i64 - t
}

/// a tick on the grid of the value being entered in an editor
pub(crate) fn snapped(ed: &Editor, tick: f64) -> i64 { snap(&of_editor(ed), tick) }
/// the value being entered in an editor, its length in ticks
pub(crate) fn entered(ed: &Editor) -> i64 { dur(&of_editor(ed), None) }
/// ...entered at a tick
pub(crate) fn entered_at(ed: &Editor, tick: i64) -> i64 { dur(&of_editor(ed), Some(tick)) }
/// the caret at `tick` a step of the grid on (dir: -1 or 1), never before the start
pub(crate) fn stepped(ed: &Editor, tick: f64, dir: i64) -> i64 { let v = of_editor(ed); snap(&v, tick + dir as f64 * step(&v)).max(0) }

/// a letter's pitch nearest `near`, the key's accidental on it (E.pitch_for_letter)
fn pitch_for_letter(letter: &str, near: i64, fifths: i64) -> Option<i64> {
    let step = ["c", "d", "e", "f", "g", "a", "b"].iter().position(|l| *l == letter.to_ascii_lowercase())?;
    let pc = imod(STEP_PC[step] + theory::key_alters(fifths)[step], 12);
    let mut best: Option<i64> = None;
    for octave in -1..=9 {
        let p = (octave + 1) * 12 + pc;
        if (0..=127).contains(&p) && best.map_or(true, |b| (p - near).abs() < (b - near).abs()) { best = Some(p) }
    }
    best
}
/// a staff position (0 the bottom line) as a sounding pitch (E.pitch_at_pos)
fn pitch_at_pos(pos: i64, bottom: i64, fifths: i64, shift: i64) -> i64 {
    let dn = pos + bottom;
    let step = imod(dn, 7) as usize;
    let p = (idiv(dn, 7) + 1) * 12 + STEP_PC[step] + theory::key_alters(fifths)[step];
    (p - shift).min(127).max(0)
}
/// the one note of a staff of one line (percussion): any letter's, any place's
pub(crate) fn one_note(s: &StaffInfo) -> Option<i64> { theory::clef(&s.clef).one_line.then(|| s.perc_pitch.unwrap_or(60)) }

/// a drum set's staff: its drum map
pub(crate) fn drums(s: &StaffInfo) -> Option<&DrumMap> { theory::clef(&s.clef).drum.then_some(&s.drums) }

/// the key a staff is written in at a tick, its changes applied (fifths)
pub(crate) fn key_at(lay: &Layout, s: &StaffInfo, tick: f64) -> i64 {
    let mut k = s.key;
    for (mi, _) in lay.mticks.iter().enumerate().take_while(|(_, m)| m.0 as f64 <= tick) { k = s.keys.get(mi).copied().unwrap_or(k) }
    k
}
/// the clef of a staff at a tick, its changes applied
fn clef_at(s: &StaffInfo, tick: i64) -> &str { s.clef_changes.iter().take_while(|c| c.tick <= tick).last().map_or(&s.clef, |c| &c.clef) }

/// a letter typed on a staff at a tick: its pitch nearest the last one, in the key there (a
/// transposed staff's letter the written note), any letter a percussion staff's one note (none: not
/// a letter of a note); on a drum set's, the likeliest drum written on that letter
pub(crate) fn letter_pitch(lay: &Layout, s: &StaffInfo, letter: &str, tick: i64, last: i64) -> Option<i64> {
    if let Some(m) = drums(s) { return m.letter(letter) }
    let semis = s.trans.as_ref().map_or(0, |t| t.semis);
    one_note(s).or_else(|| pitch_for_letter(letter, last + semis, key_at(lay, s, tick as f64)).map(|p| p - semis))
}

/// where a note entered at the mouse goes: its position on the staff (0 the bottom line), its tick
/// on the grid, its pitch, the key there
pub(crate) struct Spot { pos: i64, pub tick: i64, pub pitch: i64, key: i64 }
/// ...at (x, y), layout units, on staff si (1-based; none: no such staff)
pub(crate) fn spot(ed: &Editor, lay: &Layout, si: usize, x: f64, y: f64) -> Option<Spot> {
    let s = lay.staves.get(si.checked_sub(1)?)?;
    let tick = snapped(ed, layout::tick_at(&lay.timemap, x));
    let key = key_at(lay, s, tick as f64);
    let pos = (8.0 - (y - s.top) * 2.0 + 0.5).floor() as i64;
    // (a drum set's: the drum written there, or the nearest one, on its own place)
    if let Some(m) = drums(s) { let pitch = m.near(pos); return Some(Spot { pos: m.at(pitch).pos, tick, pitch, key }) }
    Some(match one_note(s) {
        Some(pitch) => Spot { pos: 4, tick, pitch, key },
        None => Spot { pos, tick, pitch: pitch_at_pos(pos, theory::clef(clef_at(s, tick)).bottom, key, s.shift), key },
    })
}
/// a pitch's name in a key ("Bb4")
pub(crate) fn name_of_pitch(pitch: i64, fifths: i64) -> String {
    let (step, alter, octave) = theory::spell(pitch, fifths, false);
    let acc = match alter { -2 => "bb", -1 => "b", 1 => "#", 2 => "x", _ => "" };
    format!("{}{acc}{octave}", STEP_NAME[step as usize])
}
/// the note a click would enter, as it's drawn under the mouse: its staff (1-based), position and tick, its
/// head (the value's), its dots and the space they sit in, its ledger lines' positions, its name; entering
/// rests, the rest's: where a rest of its value sits, its glyph for its head, its dots in the third space
#[derive(Clone, Debug, PartialEq)]
pub struct Ghost { pub si: usize, pub pos: i64, pub tick: i64, pub head: &'static str, pub dots: i64, pub dot_pos: i64, pub ledgers: Vec<i64>, pub name: String }
/// ...at (x, y), layout units, on staff si (1-based; none: no such staff)
pub fn ghost(ed: &Editor, lay: &Layout, si: usize, x: f64, y: f64) -> Option<Ghost> {
    let at = spot(ed, lay, si, x, y)?;
    if ed.rest_next {
        let head = layout::rest_glyph(ed.dur as i64).unwrap_or("restQuarter");
        return Some(Ghost { si, pos: if head == "restWhole" { 6 } else { 4 }, tick: at.tick, head, dots: ed.dots as i64, dot_pos: 5,
                            ledgers: vec![], name: "Rest".into() });
    }
    let d = entered(ed);
    let s = &lay.staves[si - 1];
    let head = glyph_of(drums(s).and_then(|m| m.at(at.pitch).head).unwrap_or(""), d);
    let ledgers = (at.pos..=-2).rev().chain(10..=at.pos).filter(|p| p % 2 == 0).collect();
    Some(Ghost { si, pos: at.pos, tick: at.tick, head, dots: ed.dots as i64, dot_pos: if imod(at.pos, 2) == 0 { at.pos + 1 } else { at.pos },
                 ledgers, name: drums(s).map_or_else(|| name_of_pitch(at.pitch + s.shift, at.key), |m| m.name(at.pitch)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Field;
    use crate::model::ClefChange;

    fn v(dur: i64, dots: i64, tuplet: i64) -> Val { Val { dur, dots, tuplet } }
    /// two bars of 4/4 on one staff, a space a 16th from x = 10; an editor entering quarters
    fn score(clef: &str) -> (Editor, Layout) {
        let s = StaffInfo { top: 2.0, clef: clef.into(), keys: vec![0, 2], ..StaffInfo::default() };
        let lay = Layout { staves: vec![s], mticks: vec![(0, 3840), (3840, 3840)], timemap: vec![(0.0, 10.0), (7680.0, 42.0)], ..Layout::default() };
        (Editor::default(), lay)
    }

    #[test]
    fn the_grid_and_the_lengths() {
        assert_eq!(step(&v(960, 0, 0)), 960.0);
        assert_eq!(snap(&v(960, 0, 0), 1500.0), 1920);
        assert_eq!(step(&v(480, 1, 0)), 240.0);
        assert_eq!(dur(&v(480, 1, 0), None), 720);
        assert_eq!(dur(&v(480, 2, 0), Some(0)), 840);
        assert_eq!(step(&v(15, 0, 0)), 40.0);                // (a 24th of a quarter at least)
        assert_eq!(step(&v(480, 0, 3)), 320.0);
        assert_eq!(dur(&v(480, 0, 3), None), 320);
        assert_eq!(dur(&v(480, 0, 3), Some(320)), 320);
        assert_eq!(step(&v(240, 0, 5)), 192.0);
        // septuplet 16ths: 137, 137, 137, 138... on the grid of sevenths of a quarter
        let sept = v(240, 0, 7);
        assert_eq!([0, 137, 274, 411].map(|t| dur(&sept, Some(t))), [137, 137, 137, 138]);
    }

    #[test]
    fn the_caret_steps() {
        let mut ed = Editor::default();
        assert_eq!([stepped(&ed, 960.0, 1), stepped(&ed, 960.0, -1), stepped(&ed, 0.0, -1)], [1920, 0, 0]);
        ed.set("dur", Field::Num(3840.0)).unwrap();          // (a whole note: a quarter at a time)
        assert_eq!(stepped(&ed, 1000.0, 1), 1920);
    }

    #[test]
    fn pitches() {
        assert_eq!(pitch_for_letter("c", 72, 0), Some(72));
        assert_eq!(pitch_for_letter("B", 72, 0), Some(71));
        assert_eq!(pitch_for_letter("f", 72, 1), Some(66));   // (F# a tritone either way: the lower)
        assert_eq!(pitch_for_letter("h", 72, 0), None);
        assert_eq!(pitch_at_pos(0, 30, 0, 0), 64);
        assert_eq!(pitch_at_pos(0, 18, 0, 0), 43);
        assert_eq!(pitch_at_pos(-40, 30, 0, 0), 0);
        assert_eq!(pitch_at_pos(8, 30, -1, 12), 65);         // (F5 shown an octave up: F4)
    }

    #[test]
    fn on_a_drum_set() {
        let (ed, lay) = score("drumset");
        let s = &lay.staves[0];
        assert_eq!(["c", "f", "g", "h"].map(|l| letter_pitch(&lay, s, l, 0, 60)), [Some(38), Some(36), Some(42), None]);
        // (over the top line: the hi-hat; the third space: the snare; far under the staff: the nearest drum)
        let at = |y: f64| { let g = ghost(&ed, &lay, 1, 10.0, y).unwrap(); (g.pos, g.head, g.name) };
        assert_eq!(at(1.5), (9, "noteheadXBlack", "Closed hi-hat".into()));
        assert_eq!(at(3.5), (5, "noteheadBlack", "Snare".into()));
        assert_eq!(at(20.0), (-1, "noteheadXBlack", "Pedal hi-hat".into()));
    }

    #[test]
    fn a_letters_note() {
        let (_, mut lay) = score("treble");
        assert_eq!(letter_pitch(&lay, &lay.staves[0], "f", 0, 65), Some(65));
        assert_eq!(letter_pitch(&lay, &lay.staves[0], "f", 3840, 65), Some(66), "D major from bar 2");
        lay.staves[0].trans = Some(theory::Trans { semis: 2, fifths: 2, steps: 1 });
        assert_eq!(letter_pitch(&lay, &lay.staves[0], "c", 0, 60), Some(58), "a B flat clarinet's written C");
        lay.staves[0].clef = "percussion".into();
        assert_eq!(letter_pitch(&lay, &lay.staves[0], "c", 0, 90), Some(60));
        lay.staves[0].perc_pitch = Some(81);
        assert_eq!(letter_pitch(&lay, &lay.staves[0], "x", 0, 60), Some(81));
    }

    #[test]
    fn the_note_at_the_mouse() {
        let (mut ed, mut lay) = score("treble");
        ed.set("dots", Field::Num(1.0)).unwrap();
        // (y 3: the staff's second line from the top; x 30: bar 2's second quarter)
        assert_eq!(ghost(&ed, &lay, 1, 30.1, 3.0).unwrap(), Ghost { si: 1, pos: 6, tick: 4800, head: "noteheadBlack", dots: 1, dot_pos: 7, ledgers: vec![], name: "D5".into() });
        assert_eq!(ghost(&ed, &lay, 1, 30.1, 0.0).unwrap().name, "C#6", "in D major");
        assert_eq!(ghost(&ed, &lay, 1, 10.0, 8.6).unwrap().ledgers, [-2, -4]);
        assert_eq!(ghost(&ed, &lay, 1, 10.0, -1.0).unwrap().ledgers, [10, 12, 14]);
        lay.staves[0].clef_changes = vec![ClefChange { tick: 3840, clef: "bass".into() }];
        assert_eq!([10.0, 30.0].map(|x| spot(&ed, &lay, 1, x, 4.0).unwrap().pitch), [71, 50], "the clef there");
        lay.staves[0].clef = "percussion".into();
        let at = spot(&ed, &lay, 1, 10.0, 9.0).unwrap();
        assert_eq!((at.pos, at.pitch), (4, 60), "a percussion staff's line");
        assert!(ghost(&ed, &lay, 2, 0.0, 0.0).is_none() && ghost(&ed, &lay, 0, 0.0, 0.0).is_none());
    }

    #[test]
    fn the_rest_at_the_mouse() {
        let (mut ed, lay) = score("treble");
        ed.set("rest_next", Field::Bool(true)).unwrap();
        ed.set("dots", Field::Num(1.0)).unwrap();
        // (where it is across the note's, on the middle line wherever the mouse is up or down)
        let want = Ghost { si: 1, pos: 4, tick: 4800, head: "restQuarter", dots: 1, dot_pos: 5, ledgers: vec![], name: "Rest".into() };
        assert_eq!(ghost(&ed, &lay, 1, 30.1, 3.0).unwrap(), want);
        assert_eq!(ghost(&ed, &lay, 1, 30.1, -4.0).unwrap(), want);
        ed.set("dur", Field::Num(240.0)).unwrap();
        assert_eq!(ghost(&ed, &lay, 1, 10.0, 0.0).unwrap().head, "rest16");
        ed.set("dur", Field::Num(3840.0)).unwrap();
        let g = ghost(&ed, &lay, 1, 10.0, 0.0).unwrap();
        assert_eq!((g.head, g.pos), ("restWhole", 6), "a whole rest: hung from the fourth line");
    }
}
