//! Notes and their markings edited in the score, and the MIDI that makes: slurs, dynamics, hairpins, articulations,
//! pedal, intervals, rests, clef changes, a keyboard's two hands.
use crate::common;
use common::draw::{glyph, Kind, Op};
use common::edit::*;
use common::*;

both! {
fn marks_and_note_input() {
    let s = edit(scale());
    assert_eq!(s.heads().len(), 8);
    s.pick_to(0, 1);
    assert_eq!(s.selected(0), [0, 960]);
    s.typed("s");
    s.key_menu(CTRL_E, "f");
    s.typed("h");
    // (the slur's start: at the item's, where it can't be earlier)
    assert_eq!(s.lane(0, 19), [(0, 1), (1919, 0)]);
    let d = s.ccs_of(0, 11);
    assert!(d.len() == 2 && (d[0].v, d[0].shape, d[1].v) == (96, 1, 113), "f, a ramp from it to an implied ff: {d:?}");
    s.note_menu(3, "Articulation>Staccato");
    assert_eq!(s.lane(0, 15), [(2879, 3), (3839, 0)], "note 4 alone: before it, off before note 5");
    // C and D written after the G5, as quarters: each in the octave nearest the note before
    s.pick(4);
    s.typed_with("5", ALT);
    s.typed("n");
    s.typed("c");
    s.typed("d");
    s.keys(&[ESC]);
    let has = |s: &Session, at: i64, p: i32| s.played(0).iter().any(|n| (n.0, n.2) == (at, p));
    assert!(has(&s, 4800, 84) && has(&s, 5760, 86), "{:?}", s.played(0));
    assert_eq!(s.lane(0, 15).iter().rfind(|c| c.0 < 4800).unwrap().1, 0, "no staccato on them");
    let before = s.notes().len();
    s.pick(s.heads().len() - 1);
    s.keys(&[DELETE]);
    assert!(s.notes().len() == before - 1 && !has(&s, 6720, 84), "the last note gone");
    s.pick(0);
    s.keys_with(&[UP], SHIFT);
    s.typed_with("4", ALT);
    assert_eq!(s.midi_at(0), [(480, 73)], "a semitone up, an eighth");
    let undo = s.undo();
    for step in ["slur", "dynamic f", "crescendo", "staccato", "insert note", "delete notes", "transpose", "note value"] { assert!(undo.iter().any(|u| u == step), "{step} in {undo:?}") }
}

fn intervals_added() {
    let s = edit(scale());
    s.pick(0);
    let at0 = |s: &Session| { let mut v: Vec<(i32, bool)> = s.notes().iter().filter(|n| n.s == 0).map(|n| (n.p, n.sel)).collect(); v.sort(); v };
    s.typed("3");
    assert_eq!(at0(&s), [(72, false), (76, true)], "a third above, selected instead");
    s.typed("\"");                                            // (an AZERTY keyboard's 3)
    assert_eq!(at0(&s), [(72, false), (76, false), (79, true)]);
    s.typed_with("$", SHIFT);                                 // (a QWERTY one's Shift+4)
    assert_eq!(at0(&s), [(72, false), (74, true), (76, false), (79, false)], "a fourth below");
    s.typed_with("8", SHIFT);
    assert_eq!(at0(&s)[0], (62, true), "an octave below");
    assert_eq!(s.midi_at(0)[0], (960, 62), "as long as the chord");
    let count = |what: &str| s.undo().iter().filter(|u| *u == what).count();
    assert_eq!((count("add interval above"), count("add interval below")), (2, 2));
    s.typed_with("4", ALT);
    assert_eq!(s.midi_at(0)[0], (480, 62), "Alt+4: a value still");
}

fn an_interval_on_a_note_played_loosely() {
    // (C5 played 20 ticks late, 600 long: a quarter in the score)
    let s = edit_pushed(scale());
    let mut notes = s.notes();
    (notes[0].s, notes[0].e) = (20, 620);
    s.set_notes(0, 0, &notes);
    s.idle(3);
    s.pick(0);
    s.typed("3");
    s.typed("3");
    let first = |v: Vec<(i64, i64, i32)>| v.into_iter().filter(|n| n.0 < 960).collect::<Vec<_>>();
    assert_eq!(first(s.written(0)), [(0, 960, 72), (0, 960, 76), (0, 960, 79)], "quarters too");
    assert_eq!(first(s.played(0)), [(20, 620, 72), (20, 620, 76), (20, 620, 79)], "played like it");
}

fn staccato_plays_short() {
    let s = edit(scale());
    let both = || (s.midi_at(2880), s.written_at(2880));
    s.note_menu(3, "Articulation>Staccato");
    assert_eq!(both(), (vec![(480, 77)], vec![(960, 77)]), "half its value, a quarter still shown");
    s.typed_with("6", ALT);
    assert_eq!(both(), (vec![(960, 77)], vec![(1920, 77)]), "a half note: plays a quarter");
    s.keys_with(&[UP], SHIFT);
    assert_eq!(both(), (vec![(960, 78)], vec![(1920, 78)]), "transposed: its value kept");
    s.typed("3");
    assert_eq!(both(), (vec![(960, 78), (960, 81)], vec![(1920, 78), (1920, 81)]), "a third above it plays like it");
    s.pick(4);                                                // (the F# alone, the chord's lower head)
    s.note_menu(4, "Articulation>Staccatissimo");
    assert!(s.midi_at(2880).contains(&(480, 78)) && s.written_at(2880).contains(&(1920, 78)), "a quarter of its value: {:?}", both());
    s.note_menu(4, "Articulation>Clear articulations");
    assert!(s.midi_at(2880).contains(&(1920, 78)) && s.written_at(2880).contains(&(1920, 78)), "all of it again: {:?}", both());
    assert!(s.lane(0, 15).iter().all(|c| c.1 == 0), "{:?}", s.lane(0, 15));
    assert_eq!(s.clip_data(0, 0, "written"), "2880:81:1920:960", "kept for the notes shortened only");
    s.click(s.heads()[3]);
    s.click_with(s.heads()[4], LMB | SHIFT);
    s.keys(&[DELETE]);
    let kept = s.clip_data(0, 0, "written");
    assert!(!kept.contains("2880:78") && !kept.contains("2880:81"), "none for notes gone: {kept}");
}

fn rests() {
    let s = edit(scale());
    s.pick(1);
    s.typed("n");
    s.typed("6");
    s.typed("0");
    assert_eq!(s.starts(0), [0, 960, 3840, 4800, 5760, 6720], "a half rest at the caret: notes 3 and 4 gone");
    s.typed("4c");
    assert!(s.midi_at(3840).contains(&(480, 72)), "the caret past it: {:?}", s.midi_at(3840));
    s.keys(&[ESC]);
    s.pick(0);
    s.palette(1, 4, 2);
    assert!(!s.starts(0).contains(&0), "the palette's rest: in the note's place");
}

fn hairpins() {
    let s = edit(scale());
    s.pick_to(1, 4);
    s.typed("h");
    assert_eq!(s.dynamics(), (vec![], 2), "a hairpin, no marking added");
    s.pick_to(5, 7);
    s.typed_with("H", SHIFT);
    assert_eq!(s.dynamics(), (vec![], 4), "a second, still none");
    let first = s.hairpins().into_iter().min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    s.click(((first.x + first.x2) / 2.0, (first.y + first.y2) / 2.0));
    s.keys(&[DELETE]);
    let d = s.ccs_of(0, 11);
    assert_eq!((d[0].t, d[0].v, d[0].shape), (959, 81, 0), "no ramp: {d:?}");
    assert!(!d.iter().any(|c| c.t == 3839), "nor its implied end: {d:?}");
    assert_eq!(s.dynamics(), (vec![], 2), "the diminuendo still there");
}

fn a_hairpin_to_a_written_dynamic() {
    // (a p on note 2, a stray point on note 3, ff on note 5)
    let s = edit(scale_cc(&[cc(959, 11, 49), cc(1919, 11, 70), cc(3839, 11, 112)]));
    s.pick_to(1, 4);
    s.typed("h");
    assert_eq!(s.lane(0, 11), [(959, 49), (3839, 112)], "to its level, the point between gone");
    assert_eq!(s.dynamics(), (vec![dynamic("p"), dynamic("ff")], 2));
}

fn pedal() {
    let s = edit(scale());
    s.pick_to(1, 3);
    s.typed("p");
    assert_eq!(s.lane(0, 64), [(959, 127), (3839, 0)], "down before note 2, up before note 4 ends");
    let marks = s.pedals();
    assert_eq!(marks.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), [glyph::PED, glyph::PED_UP]);
    assert!(marks[0].2 > s.heads()[0].1, "under the staff");
    s.typed("p");
    let l = s.lane(0, 64);
    assert!(l.is_empty() || l[..l.len() - 1].iter().all(|c| c.1 == 0), "again: off: {l:?}");
    drop(s);
    let s = edit(scale_cc(&[cc(959, 64, 127), cc(3839, 64, 0)]));
    let m = s.pedals().remove(0);
    s.click((m.1 + 5.0, m.2 - 3.0));
    s.keys(&[DELETE]);
    assert_eq!((s.lane(0, 64), s.pedals().len()), (vec![], 0), "its Ped. clicked, Delete");
}
}

// ---- a keyboard's two staves, its two hands ----

const PIANO: [(i64, i64, i32); 4] = [(0, 960, 72), (0, 960, 48), (960, 1920, 76), (960, 1920, 43)];
fn piano(ccs: &[C]) -> Project { project(vec![track("Piano", vec![item(0.0, 8.0, &PIANO.map(|(s, e, p)| n(s, e, p))).ccs(ccs)])]) }
/// where the dynamics are: staff, tick, which
fn dyns(s: &Session) -> Vec<(i64, i64, String)> { s.marks_of("dyn").iter().map(|m| (num(&m["staff"]) as i64, num(&m["tick"]) as i64, str_of(&m["label"]))).collect() }
fn lower(s: &Session) -> Vec<P> { let cut = s.staff_cut(1); s.heads().into_iter().filter(|h| h.1 > cut).collect() }
fn upper(s: &Session) -> Vec<P> { let cut = s.staff_cut(1); s.heads().into_iter().filter(|h| h.1 < cut).collect() }

both! {
fn a_piano_s_pedal_and_dynamics() {
    let s = edit(piano(&[cc(0, 64, 127), cc(1900, 64, 0)]));
    let (marks, heads) = (s.pedals(), s.heads());
    assert!(marks.len() == 2 && marks.iter().all(|m| heads.iter().all(|h| m.2 > h.1)), "under the lower staff: {marks:?}");
    drop(s);
    let s = edit(piano(&[cc(0, 11, 96)]));
    assert_eq!(dyns(&s), [(1, 0, "f".to_string())], "one of no staff's own: once, the upper one's");
    drop(s);
    let s = edit(piano(&[]));
    s.click(lower(&s)[0]);
    s.key_menu(CTRL_E, "pp");
    assert_eq!(dyns(&s), [(2, 0, "pp".to_string())], "given to a note of the lower staff: that staff's");
    assert_eq!(s.track_data(0, "dynamics_staff"), "0:2;");
}

fn a_hand_s_dynamic_stays_with_its_staff() {
    let hand = |name: &str, a: i32, b: i32| track(name, vec![item(0.0, 8.0, &[n(0, 960, a), n(960, 1920, b)])]).within(0);
    let s = edit(project(vec![track("Piano", vec![]), hand("R.H.", 72, 76), hand("L.H.", 48, 43)]));
    s.click(s.heads()[1]);
    s.key_menu(CTRL_E, "pp");
    // (its staff, its height, its staff's top)
    let of = || { let m = s.marks_of("dyn").into_iter().find(|m| m["tick"] == 0).unwrap(); let k = num(&m["staff"]) as usize; (k, (num(&m["y1"]) + num(&m["y2"])) / 2.0, num(&s.layout()["staves"][k - 1]["top"]), m) };
    let at = s.mark_center(&of().3);
    s.click(at);
    s.drag(at, (at.0, at.1 + 2.0 * s.space()));
    let lifted = of();
    assert_eq!((lifted.0, s.track_data(2, "marks_dy").as_str()), (2, "dyn:0:pp=2;"), "dragged two spaces down");
    s.h.track_set(s.track(1), "ScoreEditor.gap", "2");
    s.idle(4);
    let spaced = of();
    assert_eq!((spaced.0, s.track_data(2, "dynamics_staff").as_str()), (2, "0;"));
    assert!(near(spaced.2 - lifted.2, 2.0) && near(spaced.1 - lifted.1, 2.0), "lower with its staff: {} {}, then {} {}", lifted.1, lifted.2, spaced.1, spaced.2);
}
}

fn harp(ccs: &[C]) -> Project {
    project(vec![track("Harp", vec![]),
                 track("R.H.", vec![item(0.0, 8.0, &[n(0, 960, 72).vel(100), n(960, 1920, 76).vel(100), n(1920, 2880, 79).vel(100)])]).within(0),
                 track("L.H.", vec![item(0.0, 8.0, &[n(0, 1920, 48).vel(100), n(1920, 3840, 43).vel(100)]).ccs(ccs)]).within(0)])
}
both! {
fn both_hands_get_their_instrument_s_marks() {
    let s = edit(harp(&[]));
    s.click(lower(&s)[0]);
    s.key_menu(CTRL_E, "f");
    assert_eq!((s.lane(1, 11), s.lane(2, 11)), (vec![(0, 96)], vec![(0, 96)]), "given to a left hand's note: on both");
    assert_eq!(s.dynamics().0, [dynamic("f")], "shown once");
    s.click(s.heads()[0]);
    s.click_with(s.heads()[3], LMB | SHIFT);
    s.typed("h");
    assert!(s.lane(1, 11) == s.lane(2, 11) && s.lane(2, 11).len() == 2, "a hairpin: {:?} {:?}", s.lane(1, 11), s.lane(2, 11));
    s.click(s.heads()[0]);
    s.typed("p");
    assert!(s.lane(1, 64) == s.lane(2, 64) && s.lane(2, 64).len() == 2, "a pedal: {:?} {:?}", s.lane(1, 64), s.lane(2, 64));
    drop(s);
    // (an older score's p on the left hand alone)
    let s = edit(harp(&[cc(0, 11, 49)]));
    assert_eq!(s.dynamics().0, [dynamic("p")], "shown");
    s.click_mark("dyn", 0);
    s.keys(&[DELETE]);
    assert_eq!((s.lane(1, 11), s.lane(2, 11), s.dynamics().0.len()), (vec![], vec![], 0), "deleted: gone from both");
    s.menu((s.names_x(), s.heads()[0].1), "G major / E minor");
    assert_eq!([1, 2].map(|t| s.track_data(t, "key")), ["1", "1"], "a key: both hands'");
}
}

#[test]
fn a_dynamic_s_velocities() {
    // (without the lanes: an instrument may not follow its dynamics' controller; with them, its profile's rules)
    let _one = alone();
    let s = Session::new(harp(&[]).setting("notation_lanes", "0"));
    let vels = |t: usize| s.notes_of(t).iter().map(|n| (n.s, n.vel)).collect::<Vec<_>>();
    s.click(upper(&s)[1]);
    s.key_menu(CTRL_E, "pp");
    assert_eq!(vels(1), [(0, 100), (960, 33), (1920, 33)], "from there on");
    assert_eq!(vels(2), [(0, 100), (1920, 33)], "the left hand's too");
    assert_eq!(s.dynamics().0, [dynamic("pp")]);
    s.click(upper(&s)[0]);
    s.click_with(upper(&s)[2], LMB | SHIFT);
    s.key_menu(CTRL_E, "p");
    s.typed("h");
    let v: Vec<i32> = vels(1).iter().map(|v| v.1).collect();
    assert!(v[0] == 49 && v[0] < v[1] && v[1] < v[2], "a hairpin ramps them: {v:?}");
}

// ---- what's in the MIDI already ----

#[test]
fn staccato_from_the_piano_roll() {
    let _one = alone();
    // (CC15 drawn in the MIDI editor, its notes at their whole value: made short once the instrument's profile is picked)
    let lens = |v: Vec<(i64, i64, i32)>| v.iter().map(|n| n.1 - n.0).collect::<Vec<_>>();
    let picked = |ccs: &[C]| {
        let s = Session::new(scale_cc(ccs));
        s.h.track_set(s.track(0), "ScoreEditor.midi_profile", "Sample");
        s.act("profile_changed", json!({ "tracks": [0] }));
        s.idle(2);
        s
    };
    let s = picked(&[cc(959, 15, 3), cc(2879, 15, 0)]);
    assert_eq!(lens(s.played(0)), [960, 480, 480, 960, 960, 960, 960, 960]);
    assert_eq!(lens(s.written(0)), [960; 8], "quarters still");
    drop(s);
    let s = picked(&[cc(959, 15, 3), cc(1919, 15, 0)]);
    assert_eq!(lens(s.played(0))[1], 480);
    s.click_mark("artic", 0);
    s.keys(&[DELETE]);
    assert_eq!((lens(s.played(0))[1], s.clip_data(0, 0, "written")), (960, String::new()), "its dot deleted: its whole value again");
}

#[test]
fn a_rest_cuts_a_sounding_note() {
    let _one = alone();
    // (a staccato quarter at 1920, as it's kept)
    let s = Session::new(project(vec![track("Piano", vec![item(0.0, 8.0, &[n(0, 1920, 72), n(0, 1920, 48), n(1920, 2400, 74), n(2880, 3840, 76)]).data("written", "1920:74:960:480")])]).setting("notation_lanes", "0"));
    s.click(upper(&s)[0]);
    s.typed("n");
    for at in [960, 2400] {
        s.set("caret", json!(at));
        s.set("caret_staff", json!(1));
        s.typed("0");
    }
    assert_eq!(s.played(0), [(0, 960, 72), (0, 1920, 48), (1920, 2160, 74)], "cut on its own staff only; the staccato one keeps its share; one starting in the rest gone");
    assert_eq!(s.clip_data(0, 0, "written"), "1920:74:480:240");
}

both! {
fn notes_of_one_pitch_kept_apart() {
    // two C5s back to back and a stray note-off in the second: one deleted, the other keeps its own end
    let mut notes = quarters(0, &SCALE);
    notes[1].p = 72;
    let s = edit(flute(8.0, &notes));
    let clip = s.clips(0)[0];
    let mut ev = events(&s.h.midi_raw(clip).unwrap());
    let at = ev.iter().position(|e| e.0 > 1500).unwrap();
    ev.insert(at, (1500, 0, vec![0x80, 72, 0]));
    assert!(s.h.set_midi_raw(clip, &raw_of(&ev)));
    s.idle(3);
    s.pick(1);
    s.keys(&[DELETE]);
    assert_eq!(s.raw(0, 0, 72), [(0, 1), (960, 0)], "the stray one gone");
    drop(s);
    // a held D5 over C5 D5, the second transposed: the held one cut where it starts
    let mut notes = quarters(0, &SCALE);
    notes.push(n(0, 2 * Q, 74));
    let s = edit(flute(8.0, &notes));
    s.pick(2);
    s.keys_with(&[UP], SHIFT);
    assert_eq!(s.played(0).into_iter().filter(|n| [74, 75].contains(&n.2)).collect::<Vec<_>>(), [(0, 960, 74), (960, 1920, 75)]);
    drop(s);
    // the first C5 running on into the next one (as far as the MIDI can say it: its note-offs are taken in order)
    let mut notes = quarters(0, &[72, 74, 76, 72, 79, 81, 72, 84]);
    notes[0].e = 3 * Q + Q / 2;
    let s = edit(flute(8.0, &notes));
    s.keys_with(&[CTRL_A], CTRL);
    s.keys_with(&[UP], SHIFT);
    assert_eq!(s.played(0).iter().filter(|n| n.2 == 73).map(|n| (n.0, n.1)).collect::<Vec<_>>(), [(0, 2880), (2880, 3840), (5760, 6720)]);
}

fn unpitched_percussion() {
    let p = || project(vec![track("Flute", vec![item(0.0, 8.0, &quarters(0, &[75, 70, 63]))]),
                            track("Triangle", vec![item(0.0, 8.0, &[n(0, 960, 81), n(960, 1440, 81), n(1440, 1920, 81)])])]);
    let s = edit(p());
    let (tri, ops, sp) = (lower(&s), s.score_ops(), s.space());
    let fl = upper(&s).iter().map(|h| h.1).fold(0.0, f64::max);
    let mut lines: Vec<f64> = ops.iter().filter(|o| o.is(Kind::Rect) && o.w > 300.0 && o.h <= 2.0 && o.y > fl + 30.0).map(|o| o.y).collect();
    lines.dedup();
    assert!(lines.len() == 1 && tri.len() == 3 && tri.iter().all(|h| (h.1 - lines[0]).abs() <= 1.5), "one line, every note on it: {lines:?} {tri:?}");
    let flats: Vec<&Op> = ops.iter().filter(|o| o.is_music() && o.s == glyph::FLAT).collect();
    assert!(flats.len() == 3 && flats.iter().all(|o| o.base() < lines[0] - 4.0 * sp), "the flute's key alone: {flats:?}");
    assert!(ops.iter().filter(|o| o.is(Kind::Rect) && o.h > 15.0 && o.w <= 2.0 && (o.y + o.h - lines[0]).abs() <= 3.0).count() >= 3, "stems up");
    // written: its own note, whatever the letter
    s.click(tri[2]);
    s.typed("ndg");
    s.keys(&[ESC]);
    assert_eq!(s.pitches(1), [81; 5]);
    drop(s);
    let s = edit(p());
    s.menu((s.names_x(), s.heads()[0].1), "Clef>Percussion (one line)");
    assert_eq!(s.track_data(0, "clef"), "percussion");
}

fn a_clef_changed_from_a_note() {
    let s = edit(scale());
    let before = s.heads();
    s.note_menu(4, "Clef from here>Bass");
    let (after, sp) = (s.heads(), s.space());
    assert_eq!(s.clefs(0), [(3840, "bass".to_string())], "kept with the track, from bar 2");
    // (from bar 1: the staff itself goes down, for the room above it)
    let rel = |h: &[P]| h.iter().map(|p| p.1 - h[0].1).collect::<Vec<_>>();
    for (i, (a, b)) in rel(&before).iter().zip(rel(&after)).enumerate() { assert!((a - b - if i < 4 { 0.0 } else { 6.0 * sp }).abs() < 0.6, "note {i}: {a} to {b}, 12 steps up from bar 2 on") }
    let ops = s.score_ops();
    let of = |g: &str| ops.iter().filter(|o| o.is_music() && o.s == g).collect::<Vec<_>>();
    let (small, full) = (of(glyph::CLEF_F), of(glyph::CLEF_G));
    assert!(small.len() == 1 && small[0].size < full[0].size && before[3].0 < small[0].x && small[0].x < after[4].0, "a smaller one before bar 2's notes: {small:?}");
    // note input by that clef: its middle line's D3
    let middle = s.staff_tops()[0] + 2.0 * sp;
    s.click(after[5]);
    s.typed("n");
    s.click((after[6].0, middle));
    assert_eq!(s.notes().iter().filter(|n| n.sel).map(|n| n.p).collect::<Vec<_>>(), [50]);
    s.keys(&[ESC]);
    s.click((small[0].x + 6.0, small[0].base() - 4.0));
    s.keys(&[DELETE]);
    assert_eq!(s.clefs(0), [], "clicked, Delete: gone");
}

fn a_clef_changed_at_a_beat() {
    // (bar 1: a note, then nothing)
    let s = edit(flute(8.0, &[n(0, 960, 72), n(3840, 4800, 79)]));
    let h = s.heads();
    s.menu((h[0].0 + (h[1].0 - h[0].0) * 0.55, h[0].1), "Clef from beat 3 of bar 1>Alto");
    assert_eq!(s.clefs(0), [(1920, "alto".to_string())]);
}

fn a_tremolo() {
    let s = edit(scale());
    // (its strokes: filled slants; none before)
    let strokes = || s.score_ops().into_iter().filter(|o| o.is(Kind::Tri)).collect::<Vec<_>>();
    let before = strokes().len();
    s.note_menu(2, "Tremolo>3 strokes (unmeasured)");
    let now = strokes();
    assert_eq!(now.len() - before, 3);
    if !lanes() { assert_eq!(s.lane(0, 102), [(1919, 3), (2879, 0)], "before note 3, off after it") }
    let (mut x, mut y) = ((f64::MAX, f64::MIN), (f64::MAX, f64::MIN));
    for o in &now[before..] { for q in o.pts.chunks(2) { x = (x.0.min(q[0]), x.1.max(q[0])); y = (y.0.min(q[1]), y.1.max(q[1])) } }
    s.click(((x.0 + x.1) / 2.0, (y.0 + y.1) / 2.0));
    s.keys(&[DELETE]);
    assert_eq!(strokes().len(), before, "clicked, Delete: none");
    assert!(s.lane(0, 102).iter().all(|c| c.1 == 0));
}
}
