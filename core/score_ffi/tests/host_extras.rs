//! What the editor reads of REAPER's that FileHost hasn't (common/daw.rs): the items selected in REAPER, a track's
//! effects and its instrument, and the MIDI each frame reads. Bars put in through the host's own time put in.
use crate::common;
use common::edit::*;
use common::*;

/// the heads on the first staff of the first line, from the left
fn first_staff(s: &Session) -> Vec<P> {
    let h = s.heads();
    let mut row: Vec<P> = h.iter().copied().filter(|p| (p.1 - h[0].1).abs() < 35.0).collect();
    row.sort_by(|a, b| a.0.total_cmp(&b.0));
    row
}
const RUBATO: &str = "Tempo (rit., accel., a tempo...)>Rubato from a recorded take (its item selected in REAPER)";
/// bars 1-2 selected, Rubato from a recorded take: what a message box or the banner said
fn rubato_from_a_take(s: &Session) -> String {
    if s.said().is_some() { s.say_yes(false) }
    s.win(|w| w.boxes.clear());
    let row = first_staff(s);
    let mid = |i: usize| ((row[i].0 + row[i + 1].0) / 2.0, row[0].1);
    s.click(mid(0));
    s.click_with(mid(4), LMB | SHIFT);
    s.menu(mid(1), RUBATO);
    s.win(|w| w.boxes.last().cloned()).or_else(|| s.notice()).unwrap_or_default()
}
fn item_of(s: &Session, t: usize) -> ItemId { s.h.items(s.track(t)).unwrap()[0].id }

#[test]
fn an_instrument_track_without_notes_is_a_staff() {
    let _one = alone();
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 8.0, &quarters(0, &[72, 74]))]), track("Oboe", vec![]).instrument(0)]));
    s.idle(2);
    assert_eq!(s.texts().iter().filter(|o| o.s == "Oboe").count(), 1);
    drop(s);
    // (a folder of a sampled ensemble's: its instrument is its tracks', no staff of its own)
    let mut p = orchestra();
    p.tracks[0] = p.tracks[0].clone().instrument(0);
    let s = Session::new(p);
    s.idle(2);
    let names: Vec<String> = s.texts().into_iter().map(|o| o.s).filter(|t| ["Strings", "Violins I"].contains(&t.as_str())).collect();
    assert_eq!(names, ["Violins I"], "a folder hosting an instrument gets no staff");
}

// ---- rubato from a take recorded in REAPER, its item selected there ----

/// the flute's scale, and on a track of its own the same played slowing from 120 to 85 quarters a minute
fn recorded() -> Project {
    let (mut t, mut played) = (0.0, vec![]);
    for (b, &p) in SCALE.iter().enumerate() {
        let at = (t * 1920.0_f64).round() as i64;
        played.push(n(at, at + 900, p));
        t += 60.0 / (120.0 - 40.0 * b as f64 / 8.0);
    }
    project(vec![track("Flute", vec![item(0.0, 8.0, &quarters(0, &SCALE))]), track("Take", vec![item(0.0, 8.0, &played)])])
}

#[test]
fn rubato_from_a_recorded_take() {
    let _one = alone();
    let s = Session::new(recorded());
    s.idle(1);
    s.daw.selected.replace(vec![item_of(&s, 1)]);
    rubato_from_a_take(&s);
    assert!(near_by(s.qpm(0.5), 120.0, 0.08) && near_by(s.qpm(7.5), 85.0, 0.08) && near(s.qpm(8.5), 120.0),
            "the bars follow it, 120 after them: {} {} {}", s.qpm(0.5), s.qpm(7.5), s.qpm(8.5));
    let drawn: Vec<String> = s.texts().into_iter().map(|o| o.s).collect();
    assert!(drawn.iter().any(|t| t == "rubato (as played)") && drawn.iter().filter(|t| *t == "=").count() <= 1, "no q = marks inside: {drawn:?}");
    let label = s.texts().into_iter().find(|o| o.s == "rubato (as played)").unwrap();
    s.click((label.x + 6.0, label.y + 10.0));
    s.keys(&[DELETE]);
    assert!(near(s.qpm(3.5), 120.0) && near(s.qpm(7.5), 120.0) && !s.texts().iter().any(|o| o.s == "rubato (as played)"), "deleted: the tempo map it replaced back");
}

#[test]
fn rubato_from_a_take_that_isn_t_one() {
    let _one = alone();
    let s = Session::new(recorded());
    s.idle(1);
    let said = rubato_from_a_take(&s);
    assert!(said.starts_with("No item is selected in REAPER.") && said.contains("Record yourself playing these bars")
            && said.contains("disarm the track you recorded on"), "nothing selected: says so, and how it goes: {said}");
    s.daw.selected.replace(vec![item_of(&s, 1), item_of(&s, 0)]);
    let said = rubato_from_a_take(&s);
    assert!(said.starts_with("Several items are selected"), "{said}");
    drop(s);
    // (a part of the score selected by mistake: none of its notes fit, no tempo made up)
    let bassoon = quarters(0, &[37, 39, 42, 44, 46, 37, 39, 42]);
    let s = Session::new(project(vec![track("Flute", vec![item(0.0, 8.0, &quarters(0, &SCALE))]), track("Bassoon", vec![item(0.0, 8.0, &bassoon)])]));
    s.idle(1);
    s.daw.selected.replace(vec![item_of(&s, 1)]);
    let said = rubato_from_a_take(&s);
    assert!(said.starts_with("None of the 8 notes of the item selected in REAPER (on Bassoon) fit these bars' notes.") && near(s.qpm(3.5), 120.0), "{said}");
}

// ---- a bar put in (Ctrl+Shift+B): the host's time put in after the bar selected, or the edit cursor's ----

#[test]
fn an_empty_bar_put_in() {
    let _one = alone();
    let s = Session::new(scale());
    s.idle(1);
    s.click(s.between(0, 1));
    s.keys_with(&[2], CTRL | SHIFT);
    let items = |s: &Session| s.h.items(s.track(0)).unwrap().iter().map(|i| (i.pos, i.len)).collect::<Vec<_>>();
    assert_eq!((items(&s), s.last_undo()), (vec![(0.0, 2.0), (4.0, 6.0)], "insert bar".into()), "a bar's empty space (2 s to 4 s) after bar 1, one step");
    s.keys_with(&[2], CTRL | SHIFT);
    assert_eq!(items(&s), [(0.0, 2.0), (6.0, 6.0)], "again: after the new bar, selected (4 s to 6 s)");
}

// ---- the late instruments of the tests' profile (Sample: its struck and plucked ones, 28 ms behind) ----

#[test]
fn late_instruments_played_earlier() {
    let _one = alone();
    let player = |inst: f64| vec![fx("JS: Sample/Sample Player.jsfx", &[inst])];
    let sample = |t: Tr| t.data("midi_profile", "Sample");
    let note = |p| vec![item(0.0, 8.0, &[n(0, Q, p)])];
    // (a piano's hands, the left without the player: it goes to the right's; a flute, on time; a harp with an offset of
    // its own; a track without the player)
    let p = project(vec![track("Piano", vec![]),
                         sample(track("R.H.", vec![item(0.0, 8.0, &[n(0, 240, 55), n(240, 480, 60), n(480, 720, 64), n(720, 960, 67), n(960, 4 * Q, 72)])]).within(0).fx(&player(65.0))),
                         sample(track("L.H.", vec![item(0.0, 8.0, &[n(Q, 4 * Q, 48)])]).within(0)),
                         sample(track("Flute", note(72)).fx(&player(1.0))),
                         sample(track("Harp", note(60)).fx(&player(65.0)).value("D_PLAY_OFFSET", -0.005).value("I_PLAY_OFFSET_FLAG", 0.0)),
                         sample(track("Synth", note(60)))]);
    let s = Session::new(p);
    s.idle(3);
    let offsets: Vec<(f64, f64)> = (1..6).map(|t| (s.h.track_value(s.track(t), "D_PLAY_OFFSET").unwrap(), s.h.track_value(s.track(t), "I_PLAY_OFFSET_FLAG").unwrap())).collect();
    assert_eq!(offsets, [(-0.028, 0.0), (-0.028, 0.0), (0.0, 0.0), (-0.005, 0.0), (0.0, 0.0)]);
    s.tab_menu("score", 0);
    assert!(!s.win(|w| w.last_menu.clone()).contains("Sample timing"), "no switch for it: always on");
}

// ---- only what changed read again ----

#[test]
fn only_what_changed_is_read_again() {
    let _one = alone();
    let tracks = (1..=8).map(|t| track(&format!("Track {t}"), vec![item(0.0, 200.0, &(0..384).map(|i| n(i * Q / 2, (i + 1) * Q / 2, 60 + ((t * 3 + i) % 20) as i32)).collect::<Vec<_>>())])).collect();
    let s = Session::new(project(tracks));
    s.idle(1);
    s.count_reads();
    let h = s.heads();
    s.count_reads();
    s.click(h[2]);
    let (clicked, lit) = (s.reads(), s.heads_lit());
    assert!(clicked.is_empty() && lit.len() == 1 && (lit[0].0 - h[2].0).abs() < 8.0, "a note clicked: coloured at once, nothing read: {clicked:?} {lit:?}");
    s.count_reads();
    s.keys_with(&['6' as i64], ALT);
    assert_eq!(s.reads(), ["(score)", "Track 3"], "an edit: its track's MIDI read again, the others' kept");
    let h = s.heads();
    s.count_reads();
    s.click(*h.last().unwrap());
    s.keys(&[ESC]);
    assert!(s.reads().is_empty() && s.heads_lit().is_empty(), "another clicked, then Esc: nothing read, nothing coloured");
}
