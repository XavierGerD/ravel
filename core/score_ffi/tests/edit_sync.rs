//! The score and its MIDI kept in step. The score keeps its own performance when the MIDI is changed
//! elsewhere (the piano roll): a note's exact length, a small shift of its start, its velocity. Those show as
//! differences (red, with a bar where the note really plays), synced with Push to MIDI / Pull from MIDI. Everything
//! else of the MIDI is the score's at once: a note deleted, added, transposed or moved far there. Then Humanize, a
//! track split by articulation, pooled copies, items split and glued in REAPER, and what's read again of a take.
use crate::common;
use common::draw::{Kind, Op};
use file_host::FileHost;
use common::edit::*;
use common::*;

const C5: i32 = 72;
const D5: i32 = 74;
const E5: i32 = 76;
const F5: i32 = 77;
const G5: i32 = 79;
const A5: i32 = 81;
const B5: i32 = 83;
const C6: i32 = 84;

/// what the score reads: (start, length, pitch, differs, selectable)
type Shown = (i64, i64, i32, bool, bool);
fn shown(s: &Session, t: usize) -> Vec<Shown> {
    s.front();
    let r = ask(unsafe { score_ffi::ScoreCore_SourceNotes(s.track(t).0) }, "ScoreCore_SourceNotes");
    let int = |n: &Value, k: &str| num(&n[k]).round() as i64;
    list(&r).iter().map(|n| (int(n, "s"), int(n, "e") - int(n, "s"), int(n, "p") as i32, n["diff"] == true, n["index"].is_number())).collect()
}
/// ...with its spelling (-1: none)
fn spelled(s: &Session, t: usize) -> Vec<(i64, i64, i32, bool, i64)> {
    s.front();
    let r = ask(unsafe { score_ffi::ScoreCore_SourceNotes(s.track(t).0) }, "ScoreCore_SourceNotes");
    let int = |n: &Value, k: &str| num(&n[k]).round() as i64;
    list(&r).iter().map(|n| (int(n, "s"), int(n, "e") - int(n, "s"), int(n, "p") as i32, n["diff"] == true, n["spell"].as_f64().map_or(-1, |v| v as i64))).collect()
}
/// the MIDI, in the project's ticks: (start, end, pitch, velocity)
fn midi(s: &Session, t: usize) -> Vec<(i64, i64, i32, i32)> {
    let mut v = vec![];
    for i in s.daw.items(s.track(t)).unwrap() {
        let at = (s.h.time_qn(i.pos).unwrap() * Q as f64).round() as i64;
        v.extend(notes_of(s.h, i.take.unwrap().0).iter().map(|n| (at + n.s, at + n.e, n.p, n.vel)));
    }
    v.sort();
    v
}
/// a clip's written layer, its notes ("v1" left out)
fn layer(s: &Session, t: usize, i: usize) -> Vec<String> { s.clip_data(t, i, "layer").split(' ').skip(1).map(String::from).collect() }
/// an edit in REAPER's MIDI editor, of an item's notes
fn roll(s: &Session, t: usize, i: usize, f: impl FnOnce(&mut Vec<N>)) {
    let clip = s.clips(t)[i];
    let mut v = notes_of(s.h, clip);
    f(&mut v);
    v.sort_by_key(|n| n.s);
    set_notes(s.h, clip, &v);
    s.idle(3);
}
fn of(v: Vec<Shown>, p: i32) -> Vec<Shown> { v.into_iter().filter(|n| n.2 == p).collect() }
/// what's written as it was: 8 quarters
fn written() -> Vec<Shown> { (0i64..).zip(SCALE).map(|(i, p)| (i * Q, Q, p, false, true)).collect() }
fn red_heads(s: &Session) -> usize { s.score_ops().iter().filter(|o| o.is_head() && (o.c[0] - 0.86).abs() < 0.006).count() }
/// the faint bars where notes that differ really play
fn play_bars(s: &Session) -> Vec<Op> { s.ops().into_iter().filter(|o| o.is(Kind::Rect) && o.coloured([0.86, 0.12, 0.1]) && near(o.c[3], 0.3)).collect() }
fn says(s: &Session, what: &str) -> bool { s.texts().iter().any(|o| o.s.contains(what)) || [s.notice(), s.said(), s.message()].iter().flatten().any(|t| t.contains(what)) }
/// an instrument's menu, a right-click on its name
fn name_menu(s: &Session, t: usize, pick: &str) { s.menu((s.names_x(), s.staff_tops()[t] + 2.0 * s.space()), pick) }
fn both_staves() -> Project {
    project(vec![track("Flute", vec![item(0.0, 4.0, &quarters(0, &[72, 74, 76, 77]))]), track("Oboe", vec![item(0.0, 4.0, &quarters(0, &[65, 67, 69, 70]))])])
}

// ---- score edits reach the MIDI ----

#[test]
fn score_edits_reach_the_midi() {
    let _one = alone();
    let s = edit_pushed(scale());
    s.pick(2);
    s.keys(&[DELETE]);
    assert!(midi(&s, 0).iter().all(|m| m.2 != E5) && of(shown(&s, 0), E5).is_empty() && layer(&s, 0, 0).iter().all(|r| !r.contains(":76:")),
            "a note deleted in the score: gone from the MIDI, the score and the written layer: {:?}", shown(&s, 0));
    drop(s);

    let s = edit_pushed(scale());
    s.click(s.between(0, 1));
    s.keys(&[DELETE]);
    assert_eq!((shown(&s, 0).iter().map(|n| n.0).collect::<Vec<_>>(), midi(&s, 0).iter().map(|m| m.0).collect::<Vec<_>>()),
               (vec![3840, 4800, 5760, 6720], vec![3840, 4800, 5760, 6720]), "a bar deleted: its notes gone everywhere");
    drop(s);

    let s = edit_pushed(scale());
    s.piano_roll(0, |n| n[2].s = 1940);
    s.pick(2);
    s.keys(&[DELETE]);
    assert!(midi(&s, 0).iter().all(|m| m.2 != E5) && of(shown(&s, 0), E5).is_empty(), "a nudged note deleted: gone everywhere, nothing left behind");
    drop(s);

    let s = edit_pushed(scale());
    s.piano_roll(0, |n| n[1].e = 1600);
    s.pick(1);
    s.keys_with(&[UP], SHIFT);
    assert_eq!(shown(&s, 0).into_iter().filter(|n| n.0 == 960).collect::<Vec<_>>(), [(960, 960, 75, true, true)], "a tweaked note transposed: up a semitone, still differing");
    assert!(midi(&s, 0).contains(&(960, 1600, 75, 96)), "...its tweak kept: {:?}", midi(&s, 0));
}

// ---- MIDI edits: what reaches the score ----

#[test]
fn midi_edits_reach_the_score() {
    let _one = alone();
    let s = edit_pushed(scale());
    s.piano_roll(0, |n| { n.remove(2); });
    assert_eq!(shown(&s, 0).iter().map(|n| n.2).collect::<Vec<_>>(), [C5, D5, F5, G5, A5, B5, C6], "a note deleted in the MIDI: gone from the score at once");
    assert!(layer(&s, 0, 0).iter().all(|r| !r.starts_with("1920:")), "...and from the written layer");
    drop(s);

    let s = edit_pushed(scale());
    s.piano_roll(0, |v| v.push(n(480, 960, 79).vel(90)));
    assert_eq!(shown(&s, 0).into_iter().filter(|n| n.0 == 480).collect::<Vec<_>>(), [(480, 480, G5, false, true)], "a note added: in the score as it is");
    assert!(layer(&s, 0, 0).contains(&"480:79:480:90".into()), "...written into the layer");
    drop(s);

    let s = edit_pushed(scale());
    s.piano_roll(0, |n| n[3].p = 78);
    assert_eq!(shown(&s, 0).into_iter().filter(|n| n.0 == 2880).collect::<Vec<_>>(), [(2880, 960, 78, false, true)], "a pitch changed: the score follows");
    assert!(layer(&s, 0, 0).contains(&"2880:78:960:96".into()), "...and the layer");
    drop(s);

    let s = edit_pushed(scale());
    s.piano_roll(0, |n| (n[5].s, n[5].e) = (5280, 6240));
    assert_eq!(of(shown(&s, 0), A5), [(5280, 960, A5, false, true)], "a note moved half a beat: the score follows");
}

#[test]
fn tweaks_in_the_midi_differ() {
    let _one = alone();
    let s = edit_pushed(scale());
    s.piano_roll(0, |n| { n[2].s = 1940; n[4].e = 4320; n[6].vel = 60 });
    let got = shown(&s, 0);
    assert_eq!(got.iter().map(|n| (n.0, n.1, n.2)).collect::<Vec<_>>(), written().iter().map(|n| (n.0, n.1, n.2)).collect::<Vec<_>>(), "nudged, shortened, softened: kept as written");
    assert_eq!(got.iter().map(|n| n.3).collect::<Vec<_>>(), [false, false, true, false, true, false, true, false], "...and differing");
    assert_eq!((red_heads(&s), play_bars(&s).len()), (0, 0), "Differences off: nothing red, no bars");
    s.tab_menu("midi", "Differences");
    s.idle(2);
    assert_eq!((red_heads(&s), play_bars(&s).len()), (3, 3), "Differences: those three red, a bar where each plays (B5's velocity only differs)");
}

#[test]
fn the_midi_editor_open_on_the_take() {
    let _one = alone();
    let s = edit_pushed(scale());
    s.daw.editor.set(Some(s.clips(0)[0]));
    s.piano_roll(0, |v| { v.remove(1); v.push(n(7200, 7680, 86).vel(90)) });
    assert_eq!(shown(&s, 0).iter().map(|n| n.2).collect::<Vec<_>>(), [C5, E5, F5, G5, A5, B5, C6, 86], "a note deleted and one added there: in the score at once");
    assert!(layer(&s, 0, 0).contains(&"960:74:960:96".into()), "...the layer waits while it's open (a note just drawn is often resized next)");
    s.piano_roll(0, |v| v.last_mut().unwrap().e = 7440);
    s.daw.editor.set(None);
    s.h.item_set(s.h.items(s.track(0)).unwrap()[0].id, "B_LOOPSRC", 0.0);
    s.idle(3);
    let l = layer(&s, 0, 0);
    assert!(!l.contains(&"960:74:960:96".into()) && l.contains(&"7200:86:240:90".into()), "...caught up once closed: D5 gone, the new D6 a 16th: {l:?}");
}

// ---- Push / Pull: the selected notes or bars, never the whole score at once ----

#[test]
fn push_to_midi() {
    let _one = alone();
    let s = edit_pushed(scale());
    s.piano_roll(0, |n| { n[2].s = 1940; n[4].e = 4320; n[6].vel = 60; n[3].p = 78; n.remove(1); });
    let before = midi(&s, 0);
    s.press("push");
    assert_eq!(midi(&s, 0), before, "nothing selected: nothing changes");
    assert!(says(&s, "select notes or bars first"), "...it says to select notes or bars");
    let bar1 = s.between(0, 1);
    s.click(s.between(3, 4));                                   // bar 2 (C5 E5 F#5 | G5 A5 B5 C6)
    s.press("push");
    let m = midi(&s, 0);
    assert!(m.contains(&(3840, 4800, G5, 96)) && m.contains(&(5760, 6720, B5, 96)) && m.contains(&(1940, 2880, E5, 96)), "bar 2: G5 and B5 as written again, bar 1's E5 left alone: {m:?}");
    s.click_with(bar1, LMB | SHIFT);
    s.press("push");
    let m = midi(&s, 0);
    assert!(m.contains(&(1920, 2880, E5, 96)) && m.contains(&(3840, 4800, G5, 96)) && m.contains(&(5760, 6720, B5, 96)), "bars 1-2: as written again: {m:?}");
    assert!(m.contains(&(2880, 3840, 78, 96)) && m.iter().all(|x| x.2 != D5), "...what isn't performance stays as the MIDI has it: {m:?}");
    assert!(shown(&s, 0).iter().all(|n| !n.3), "...nothing differs");
}

#[test]
fn pull_from_midi() {
    let _one = alone();
    let s = edit_pushed(scale());
    s.piano_roll(0, |n| { n[2].s = 1940; n[4].e = 4320; n[6].vel = 60 });
    let before = layer(&s, 0, 0);
    s.press("pull");
    assert_eq!(layer(&s, 0, 0), before, "nothing selected: the score as written");
    let bar1 = s.between(0, 1);
    s.click(s.between(4, 5));
    s.press("pull");
    let got = shown(&s, 0);
    assert!(got.contains(&(3840, 480, G5, false, true)) && got.contains(&(1920, 960, E5, true, true)), "bar 2: G5 written an 8th, bar 1's E5 as it was: {got:?}");
    s.click_with(bar1, LMB | SHIFT);
    s.press("pull");
    let got = shown(&s, 0);
    assert!(got.contains(&(1940, 940, E5, false, true)) && got.contains(&(3840, 480, G5, false, true)) && got.iter().all(|n| !n.3), "bars 1-2: the MIDI's performance taken: {got:?}");
    assert!(layer(&s, 0, 0).contains(&"5760:83:960:60".into()), "...B5's velocity the score's");
}

#[test]
fn push_and_pull_from_the_menus() {
    let _one = alone();
    let s = edit_pushed(scale());
    s.piano_roll(0, |n| { n[2].e = 2400; n[4].e = 4320 });
    s.pick(2);
    s.note_menu(2, "Playback>Push to MIDI (the selected notes as written)");
    let m = midi(&s, 0);
    assert!(m.contains(&(1920, 2880, E5, 96)) && m.contains(&(3840, 4320, G5, 96)), "a note's menu, Push on E5: only E5 as written: {m:?}");
    s.pick(4);
    s.note_menu(4, "Playback>Pull from MIDI (the selected notes as they play)");
    let got: Vec<_> = shown(&s, 0).into_iter().filter(|n| [E5, G5].contains(&n.2)).collect();
    assert_eq!(got, [(1920, 960, E5, false, true), (3840, 480, G5, false, true)], "...Pull on G5: only G5 written as it plays");
    drop(s);

    let s = edit_pushed(both_staves());
    s.piano_roll(0, |n| n[0].e = 480);
    s.piano_roll(1, |n| n[0].e = 480);
    name_menu(&s, 0, "Push to MIDI (this instrument");
    assert!(midi(&s, 0).contains(&(0, 960, 72, 96)) && midi(&s, 1).contains(&(0, 480, 65, 96)), "an instrument's menu, Push on the flute: the flute's C5 a quarter again, the oboe's still short");
    name_menu(&s, 0, "Pull from MIDI (this instrument");
    assert!(shown(&s, 0).iter().all(|n| !n.3) && shown(&s, 1)[0].3, "...Pull on the flute: nothing to take, the oboe still differs");
}

#[test]
fn staccato_s_share() {
    let _one = alone();
    let s = edit_pushed(scale());
    s.pick(1);
    s.note_menu(1, "Articulation>Staccato");
    assert!(midi(&s, 0).contains(&(960, 1440, D5, 96)) && of(shown(&s, 0), D5) == [(960, 960, D5, false, true)], "a staccato D5: plays an 8th, written a quarter, no difference");
    s.piano_roll(0, |n| n[1].e = 1300);
    s.press("push");
    assert!(midi(&s, 0).contains(&(960, 1440, D5, 96)), "Push on it tweaked: back to its staccato share");
    s.piano_roll(0, |n| n[1].e = 1200);
    s.press("pull");
    assert_eq!(of(shown(&s, 0), D5), [(960, 480, D5, false, true)], "Pull: written twice what it plays (a staccato note plays half)");
}

// ---- Humanize ----

fn humanize(s: &Session, typed: &str, how: impl FnOnce(&Session)) {
    s.type_in(typed);
    how(s);
    s.idle(3);
    s.win(|w| w.input = None);
}

#[test]
fn humanize_bar_1() {
    let _one = alone();
    for push in [true, false] {
        let s = if push { edit_pushed(scale()) } else { edit(scale()) };
        let (was, notes) = (layer(&s, 0, 0), midi(&s, 0));
        humanize(&s, "12|6|8|10|6", |s| s.press("humanize"));
        assert_eq!(midi(&s, 0), notes, "push {push}: nothing selected: nothing changes");
        s.click(s.between(0, 1));
        let n0 = s.undo().len();
        humanize(&s, "40|0|0|x|6", |s| s.press("humanize"));
        s.keys(&[ESC]);
        assert_eq!(midi(&s, 0), notes, "push {push}: a word for a number: nothing changes");
        humanize(&s, "40|10|8|20|10", |s| s.press("humanize"));
        let m = midi(&s, 0);
        let late: Vec<i64> = m[..4].iter().zip(&notes).map(|(a, b)| a.0 - b.0).collect();
        assert!(late.iter().all(|x| (0..60).contains(x)) && late.iter().any(|x| *x != 0), "push {push}: bar 1 a little late, less than half a 32nd: {late:?}");
        assert!(m.iter().zip(&notes).all(|(a, b)| a.1 - a.0 == b.1 - b.0) && m[4..] == notes[4..], "push {push}: ...as long as before, bar 2 as it was: {m:?}");
        assert!(m[..4].iter().zip(&notes).any(|(a, b)| a.3 != b.3) && s.undo().len() - n0 == 1, "push {push}: ...velocities changed, one undo step");
        assert!(layer(&s, 0, 0) == was && shown(&s, 0).iter().map(|n| (n.0, n.1, n.2)).eq(written().iter().map(|n| (n.0, n.1, n.2))), "push {push}: ...the score as it was");
        let first = m;
        humanize(&s, "40|10|8|20|10", |s| s.press("humanize"));
        let m = midi(&s, 0);
        assert!(m != first && m[..4].iter().zip(&notes).all(|(a, b)| (0..60).contains(&(a.0 - b.0))) && layer(&s, 0, 0) == was, "push {push}: again: another playing, from the written notes");
        s.press("push");
        assert!(midi(&s, 0) == notes && layer(&s, 0, 0) == was, "push {push}: Push to MIDI: as written again");
    }
}

#[test]
fn humanize_keeps_staccato_and_slurs() {
    let _one = alone();
    let s = edit(scale());
    s.pick(1);
    s.note_menu(1, "Articulation>Staccato");
    s.click(s.between(4, 5));                                   // bar 2 slurred
    s.typed("s");
    let (was, notes, seen) = (layer(&s, 0, 0), midi(&s, 0), shown(&s, 0));
    humanize(&s, "40|20|0|0|0", |s| name_menu(s, 0, "Humanize this instrument"));
    let m = midi(&s, 0);
    let d5 = *m.iter().find(|n| n.2 == D5).unwrap();
    assert!(d5.0 > 960 && d5.1 - d5.0 == 480, "a staccato note late, still its share: {d5:?}");
    assert!(m[4..].iter().map(|n| (n.0, n.1, n.2)).eq(notes[4..].iter().map(|n| (n.0, n.1, n.2))), "the slurred bar's starts and lengths kept: {m:?}");
    let pl = |v: Vec<Shown>| v.into_iter().map(|n| (n.0, n.1, n.2)).collect::<Vec<_>>();
    assert!(pl(shown(&s, 0)) == pl(seen) && layer(&s, 0, 0) == was, "the score the same");
}

// ---- Quantize score ----

/// a flute's 8 quarters as played in: each a little early or late, held short or into the next; the third
/// held just over half the way to the next, the sixth just under (staccato)
fn played_in() -> Project {
    let off = [25, -30, 40, -20, 10, 35, -15, 20];
    let len = [Q - 150, Q + 60, Q / 2 + 100, Q - 40, Q + 30, Q / 2 - 40, Q - 200, Q - 60];
    flute(8.0, &(0..8).map(|i| n(i as i64 * Q + off[i], i as i64 * Q + off[i] + len[i], SCALE[i])).collect::<Vec<_>>())
}
/// what the score reads: (start, length, pitch)
fn read(s: &Session) -> Vec<(i64, i64, i32)> { shown(s, 0).iter().map(|n| (n.0, n.1, n.2)).collect() }
const WHOLE: &str = "No notes are selected: the whole score will be quantized.";
/// Quantize score, how far off the grid it catches a note picked in its dialog (its slider's stop: 0 on the
/// grid only, 4 a 16th), from where `how` asks for it (nothing selected: OK to the whole score)
fn quantize(s: &Session, reach: usize, how: impl FnOnce(&Session)) {
    s.type_in(&reach.to_string());
    how(s);
    if s.said().as_deref() == Some(WHOLE) { s.say_yes(true) }
    s.idle(3);
    s.win(|w| w.input = None);
}

#[test]
fn quantize_score() {
    let _one = alone();
    let mut on_grid: Vec<(i64, i64, i32)> = (0i64..).zip(SCALE).map(|(i, p)| (i * Q, Q, p)).collect();
    on_grid[5].1 = Q / 2;
    for push in [false, true] {
        let s = if push { edit_pushed(played_in()) } else { edit(played_in()) };
        let (notes, n0) = (midi(&s, 0), s.undo().len());
        assert!(read(&s).iter().zip(&on_grid).all(|(a, b)| a != b), "push {push}: as played, off the grid: {:?}", read(&s));
        s.type_in("4");
        s.press("quantize");
        assert!(s.said().as_deref() == Some(WHOLE) && s.st()["said"]["title"] == "Quantize", "push {push}: nothing selected: asked first, a popup");
        s.say_yes(false);
        s.idle(3);
        assert!(s.said().is_none() && s.st()["dialog"].is_null() && s.undo().len() == n0 && midi(&s, 0) == notes
                && read(&s).iter().zip(&on_grid).all(|(a, b)| a != b), "push {push}: Cancel: nothing done, no dialog");
        quantize(&s, 4, |s| s.tab_menu("midi", "Quantize score..."));
        assert_eq!(read(&s), on_grid, "push {push}: every note on the grid for its full value, the sixth (under half the way) an 8th");
        assert_eq!(midi(&s, 0), notes, "push {push}: ...the MIDI as it was");
        assert!(shown(&s, 0).iter().all(|n| n.3), "push {push}: ...each played off where it's written: a difference");
        assert!(s.undo().len() - n0 == 1 && says(&s, "Quantized 8 notes"), "push {push}: one undo step, said");
        quantize(&s, 4, |s| s.press("quantize"));
        assert!(says(&s, "on the grid already") && s.undo().len() - n0 == 1, "push {push}: again: nothing to do, no undo step");
        s.keys_with(&[CTRL_A], CTRL);
        s.press("push");
        assert_eq!(midi(&s, 0).iter().map(|m| (m.0, m.1 - m.0, m.2)).collect::<Vec<_>>(), on_grid, "push {push}: Push to MIDI: the MIDI as now written");
        assert!(s.h.undo());
        assert!(s.h.undo());                                    // (REAPER's own Edit > Undo)
        s.idle(3);
        assert!(read(&s).iter().zip(&on_grid).all(|(a, b)| a != b) && midi(&s, 0) == notes, "push {push}: undone: as played again");
    }
}

#[test]
fn quantize_asks_how_far() {
    let _one = alone();
    const LEFT: i64 = 1818584692;
    let s = edit(played_in());
    let slider = |s: &Session| { s.idle(1); let d = s.st()["dialog"].clone(); (d["title"].as_str().unwrap_or("").to_owned(), d["fields"][0].clone()) };
    s.win(|w| w.by_hand = true);                               // (the dialog left open: answered here)
    s.press("quantize");
    s.say_yes(true);
    let (title, f) = slider(&s);
    assert!(title == "Quantize" && f["text"] == "4" && f["stops"] == json!(["On the grid only", "A 64th", "A 32nd", "A dotted 32nd", "A 16th"]),
            "a slider, a 16th at first: {title} {f}");
    s.keys(&[LEFT, LEFT]);
    assert_eq!(slider(&s).1["text"], "2", "Left: a stop down");
    s.keys(&[13]);
    s.idle(3);
    assert!(says(&s, "Quantized ") && s.st()["dialog"].is_null(), "Enter: done, closed");
    s.press("quantize");
    s.say_yes(true);
    assert_eq!(slider(&s).1["text"], "2", "the reach picked last time, asked again");
    s.keys(&[ESC]);
}

#[test]
fn quantize_the_selected_notes_and_an_instrument() {
    let _one = alone();
    let s = edit(played_in());
    let was = read(&s);
    s.pick(1);
    s.type_in("4");
    s.press("quantize");
    assert!(s.said().is_none(), "a note selected: not asked");
    s.idle(3);
    assert!(s.h.undo());
    s.idle(3);
    quantize(&s, 4, |s| s.note_menu(1, "Playback>Quantize the selected notes (the score only)..."));
    let got = read(&s);
    assert!(got[1] == (Q, was[2].0 - Q, SCALE[1]) && got[0] == was[0] && got[2..] == was[2..], "only the selected note, its end onto the next one's start: {got:?}");
    s.keys(&[ESC]);
    s.type_in("4");
    name_menu(&s, 0, "Quantize this instrument's score...");
    assert!(s.said().is_none(), "an instrument named: not asked");
    s.idle(3);
    assert_eq!(read(&s).iter().map(|n| n.0).collect::<Vec<_>>(), (0..8).map(|i| i * Q).collect::<Vec<_>>(), "the whole instrument");
}

#[test]
fn quantize_leaves_a_note_further_off_than_asked() {
    let _one = alone();
    // (the second note played a 64th less 10 late)
    let s = edit(flute(4.0, &[n(0, Q - 100, 72), n(Q + 50, 2 * Q - 80, 74), n(2 * Q, 3 * Q, 76)]));
    quantize(&s, 0, |s| s.press("quantize"));
    assert_eq!(read(&s).iter().map(|n| (n.0, n.1)).collect::<Vec<_>>(), [(0, Q + 50), (Q + 50, Q - 130), (2 * Q, Q)],
               "on the grid only: the late note as played, the first's end onto it");
    assert!(says(&s, "Quantized 1 note") && says(&s, "1 off the grid left as played"), "...and it's said");
    quantize(&s, 1, |s| s.press("quantize"));
    assert_eq!(read(&s).iter().map(|n| (n.0, n.1)).collect::<Vec<_>>(), [(0, Q), (Q, Q), (2 * Q, Q)], "a 64th: caught");
}

#[test]
fn quantize_keeps_a_marking_on_its_note() { in_both(|| {
    // (the second note played 80 ticks late: on the grid it would start before its staccato's switch)
    let s = edit(flute(4.0, &[n(0, Q, 72), n(Q + 80, 2 * Q, 74), n(2 * Q + 30, 3 * Q, 76)]));
    s.pick(1);
    s.note_menu(1, "Articulation>Staccato");
    s.keys(&[ESC]);
    quantize(&s, 4, |s| s.press("quantize"));
    let starts: Vec<i64> = read(&s).iter().map(|n| n.0).collect();
    // (the notation lanes off, the MIDI's own switches are the markings: read where the note is written all the same)
    assert_eq!(starts, [0, Q + 80, 2 * Q], "lanes {}: the staccato note kept, the others on the grid", lanes());
    assert!(says(&s, "1 kept for their markings"), "...and it's said");
    assert!(s.lane(0, 15).iter().any(|c| c.1 == 3), "...its staccato still there");
}) }

// ---- split by articulation ----

fn tracks(s: &Session) -> Vec<(String, Vec<(i64, i32)>)> {
    (0..s.h.track_count().unwrap() as usize).map(|t| (s.h.track_name(s.track(t)).unwrap(), midi(s, t).iter().map(|m| (m.0, m.2)).collect())).collect()
}

#[test]
fn split_by_articulation() {
    let _one = alone();
    let s = edit_pushed(project(vec![track("Violin", vec![item(0.0, 8.0, &quarters(0, &SCALE))]), track("Oboe", vec![item(0.0, 4.0, &[n(0, Q, 65)])])]).setting("notation_lanes", "0"));
    name_menu(&s, 0, "Split into tracks by articulation");
    assert_eq!(tracks(&s).iter().map(|t| t.0.clone()).collect::<Vec<_>>(), ["Violin", "Oboe"], "every note plain: nothing changes");
    assert!(says(&s, "all played the same way"), "...and it's said");
    // (the heads: C5, the oboe's F4, D5...)
    s.pick(2);
    s.note_menu(2, "Articulation>Staccato");
    s.pick_to(5, 7);                                            // G5 to B5 under a slur
    s.typed("s");
    let before = shown(&s, 0);
    name_menu(&s, 0, "Split into tracks by articulation");
    let got = tracks(&s);
    let want = [("Violin", vec![(0, C5), (1920, E5), (2880, F5), (6720, C6)]), ("Violin staccato", vec![(960, D5)]),
                ("Violin legato", vec![(3840, G5), (4800, A5), (5760, B5)]), ("Oboe", vec![(0, 65)])];
    assert_eq!(got, want.map(|(n, v)| (n.to_string(), v)), "the plain notes stay, the staccato and the slurred ones on tracks of their own below");
    let mut all: Vec<Shown> = (0..3).flat_map(|t| shown(&s, t)).collect();
    all.sort();
    assert_eq!(all, before, "...written as they were, nothing differs");
    assert_eq!([1, 2].map(|t| s.h.track_value(s.track(t), "B_MAINSEND").unwrap_or(1.0)), [0.0, 0.0], "...the two play through the violin's instrument, not into the master");

    assert!(s.lane(1, 15).iter().any(|c| c.1 == 3) && s.lane(2, 19).iter().any(|c| c.1 != 0), "...with their markings: {:?} {:?} {:?}", s.lane(1, 15), s.lane(2, 19), (0..3).map(|t| s.clips(t).iter().map(|c| s.h.ccs(*c).iter().map(|c| (c.ppq, c.msg2, c.msg3)).collect::<Vec<_>>()).collect::<Vec<_>>()).collect::<Vec<_>>());
}

// ---- pooled copies, a note deleted ----

#[test]
fn deleted_notes_stay_deleted() {
    let _one = alone();
    let four = quarters(0, &[72, 74, 76, 77]);
    let s = edit_pushed(project(vec![track("Flute", vec![item(0.0, 2.0, &four), item(2.0, 2.0, &four)])]));
    s.pick(2);
    s.keys(&[DELETE]);
    roll(&s, 0, 1, |n| { n.remove(2); });                      // REAPER takes it out of the pooled copy too
    assert_eq!(of(shown(&s, 0), E5), [], "pooled copy: E5 deleted in one, gone from the other's MIDI: none left on the score");
    assert!(shown(&s, 0).iter().all(|n| n.4), "...every note on the score can be selected");
    drop(s);

    let s = edit_pushed(scale());
    s.piano_roll(0, |n| { n.remove(2); });
    s.pick(0);
    s.keys_with(&[UP], SHIFT);
    assert!(of(shown(&s, 0), E5).is_empty() && midi(&s, 0).iter().all(|m| m.2 != E5), "a score edit after a note was deleted in the MIDI: it stays deleted");
}

// ---- split and glued items ----
// REAPER gives an item glued from others a copy of the MIDI but none of the Score Editor's data, and an item split off
// another a copy of the MIDI from there on (its ppq from its own start) with all of the other's data as it was (in the
// other's ppq: its written notes a split's length late). What the track's other takes wrote for those notes (written
// values, spellings, staccato lengths) comes along, so the score doesn't change

/// an item split at a time: the right part a new item, its MIDI REAPER's copy, and the left part's data (REAPER 7.86)
fn split(s: &Session, t: usize, i: usize, at: f64) { split_on(s.h, s.daw, s.track(t), i, at) }
fn split_on(h: &FileHost, daw: &Daw, t: Track, i: usize, at: f64) {
    let it = daw.items(t).unwrap()[i].clone();
    let clip = it.take.unwrap().0;
    let off = ((h.time_qn(at).unwrap() - h.time_qn(it.pos).unwrap()) * Q as f64).round() as i64;
    let (keep, right): (Vec<N>, Vec<N>) = notes_of(h, clip).into_iter().partition(|n| n.s < off);
    let ccs = h.ccs(clip);
    let (_, new) = h.midi_item_new(t, at, it.pos + it.len).unwrap();
    for (k, v) in h.clip_values(clip) { h.clip_set_bytes(new, &k, &v); }
    set_notes(h, new, &right.iter().map(|n| N { s: n.s - off, e: n.e - off, ..*n }).collect::<Vec<_>>());
    for c in ccs.iter().filter(|c| c.ppq as i64 >= off - 1) { h.cc_insert(new, &score_host::Cc { ppq: c.ppq - off as f64, ..c.clone() }); }
    for (k, c) in ccs.iter().enumerate().rev() { if c.ppq as i64 >= off - 1 { h.cc_delete(clip, k as i32); } }
    set_notes(h, clip, &keep);
    h.item_set(it.id, "D_LENGTH", at - it.pos);
}
/// items i and i + 1 glued: one new item. REAPER's timer runs the editor while it glues: a frame with the two items
/// gone and the glued one not there yet
fn glue(s: &Session, t: usize, i: usize) {
    let items = s.daw.items(s.track(t)).unwrap();
    let (a, b) = (items[i].clone(), items[i + 1].clone());
    let off = ((s.h.time_qn(b.pos).unwrap() - s.h.time_qn(a.pos).unwrap()) * Q as f64).round() as i64;
    let (ca, cb) = (a.take.unwrap().0, b.take.unwrap().0);
    let mut notes = notes_of(s.h, ca);
    notes.extend(notes_of(s.h, cb).iter().map(|n| N { s: n.s + off, e: n.e + off, sel: false, ..*n }));
    let ccs: Vec<score_host::Cc> = s.h.ccs(ca).into_iter().chain(s.h.ccs(cb).into_iter().map(|c| score_host::Cc { ppq: c.ppq + off as f64, ..c })).collect();
    s.daw.remove(ca);
    s.daw.remove(cb);
    s.idle(1);
    let (_, g) = s.h.midi_item_new(s.track(t), a.pos, b.pos + b.len).unwrap();
    set_notes(s.h, g, &notes);
    for c in &ccs { s.h.cc_insert(g, c); }
}
/// bar 2 played freely in the MIDI (G5 late, A5 short, B5 soft), A5 spelled G##, C6 staccato
fn prepared() -> Session {
    let s = edit_pushed(scale());
    s.piano_roll(0, |n| { n[4].s = 3870; n[5].e = 5300; n[6].vel = 60 });
    s.h.clip_set(s.clips(0)[0], &format!("{EXT}spell"), "4800:81:4");
    s.idle(3);
    s.pick(7);
    s.note_menu(7, "Articulation>Staccato");
    s.keys(&[ESC]);
    s
}

#[test]
fn split_and_glued_items() {
    let _one = alone();
    let s = prepared();
    let before = spelled(&s, 0);
    assert!(before.iter().map(|n| (n.0, n.1, n.2)).eq(written().iter().map(|n| (n.0, n.1, n.2))), "prepared: as written: {before:?}");
    assert_eq!(before.iter().map(|n| n.3).collect::<Vec<_>>(), [false, false, false, false, true, true, true, false], "...bar 2's played notes differing");
    assert_eq!(before[5].4, 4, "...A5 spelled G##");
    split(&s, 0, 0, 2.0);
    s.idle(3);
    assert_eq!(spelled(&s, 0), before, "split at bar 2: the score unchanged (bar 2's written values, the spelling, the staccato)");
    assert_eq!(layer(&s, 0, 1)[..3], ["0:79:960:96", "960:81:960:96", "1920:83:960:96"], "...the new item got them as its own: its layer");
    assert_eq!((s.clip_data(0, 1, "spell"), s.clip_data(0, 1, "written")), ("960:81:4".into(), "2880:84:960:480".into()), "...its spellings, its staccato length");
    glue(&s, 0, 0);
    s.idle(3);
    assert_eq!(spelled(&s, 0), before, "glued back into one: the score unchanged still");
    drop(s);

    let s = prepared();
    let before = spelled(&s, 0);
    let s = s.reopen(|h, daw| split_on(h, daw, h.track_at(0).unwrap(), 0, 2.0));
    assert_eq!(spelled(&s, 0), before, "split while the editor's closed, then opened: the score unchanged");
}

#[test]
fn glued_while_the_editor_runs() {
    let _one = alone();
    // (bar 2 its own item, played freely in the MIDI: G5 late, A5 short, B5 soft; A5 spelled G##)
    let s = edit_pushed(project(vec![track("Flute", vec![item(0.0, 2.0, &quarters(0, &SCALE[..4])), item(2.0, 2.0, &quarters(0, &SCALE[4..]))])]));
    roll(&s, 0, 1, |n| { n[0].s = 30; n[1].e = 1460; n[2].vel = 60 });
    s.h.clip_set(s.clips(0)[1], &format!("{EXT}spell"), "960:81:4");
    s.idle(3);
    let before = spelled(&s, 0);
    assert_eq!(before.iter().map(|n| (n.0, n.3, n.4)).collect::<Vec<_>>()[4..], [(3840, true, -1), (4800, true, 4), (5760, true, -1), (6720, false, -1)], "bar 2 as written, played freely, A5 spelled");
    glue(&s, 0, 0);
    s.idle(3);
    assert_eq!(spelled(&s, 0), before, "glued (a frame between the items going and the glued one coming): the score unchanged");
}

/// the score as it reads a track: each note (where, pitch, written length, spelling, look, grace flag, ornament, voice...)
/// and each marking (its kind, place, name)
fn reading(s: &Session, t: usize) -> (Vec<Value>, Vec<String>) {
    s.front();
    let r = ask(unsafe { score_ffi::ScoreCore_SourceNotes(s.track(t).0) }, "ScoreCore_SourceNotes");
    let notes = list(&r).iter().map(|n| { let mut o = n.clone(); for k in ["item", "index", "sel"] { o.as_object_mut().unwrap().remove(k); } o }).collect();
    let marks = s.marks(json!({})).iter().map(|m| format!("{} {} {} {}", m["kind"], m["tick"], m["label"], m["ev"]["artic"])).collect();
    (notes, marks)
}

#[test]
fn split_and_glued_with_all_a_note_keeps() {
    let _one = alone();
    let s = edit_pushed(scale());
    let on = |i: usize, name: &str, facts: Value| {
        s.piano_roll(0, |v| for n in v.iter_mut() { n.sel = n.s == i as i64 * Q && n.p == SCALE[i] });
        s.act(name, facts);
        s.idle(2);
    };
    // (bar 1's marked, bar 2's: each its own, a split at bar 2 to keep apart)
    on(1, "ornament", json!({ "kind": "tr" }));
    on(2, "grace", json!({}));
    on(3, "custom", json!({ "text": "x", "effect": "none" }));
    on(0, "look", json!({ "kind": "stem", "value": "d" }));
    on(4, "look", json!({ "kind": "stem", "value": "u" }));
    on(5, "ornament", json!({ "kind": "mo" }));
    on(6, "artic", json!({ "name": "x", "states": [[25, 8]] }));
    on(7, "state", json!({ "name": "x", "cc": 18, "value": 12 }));
    s.piano_roll(0, |v| for n in v.iter_mut() { n.sel = false });
    s.idle(3);
    let before = reading(&s, 0);
    // (the written records: one a note the score has, none for an ornament's notes)
    let records = |s: &Session| (0..s.clips(0).len()).map(|i| s.clip_data(0, i, "layer").split_whitespace().skip(1).count()).sum::<usize>();
    assert_eq!(records(&s), before.0.len(), "a record a note");
    let has = |m: &str| before.1.iter().any(|x| x.contains(m));
    assert!(has("\"orn\" 960 \"tr\"") && has("\"orn\" 4800 \"mo\"") && has("\"text\" 2880 \"x\"") && has("[\"accent\"]") && has("\"text\" 6720 \"pizz.\""), "marked: {:?}", before.1);
    assert!(before.0.iter().any(|n| n["grace"] == "a") && before.0.iter().any(|n| n["s"] == 3840 && n["look"] == "u"), "a grace note, a stem up: {:?}", before.0);
    split(&s, 0, 0, 2.0);
    s.idle(3);
    let after = reading(&s, 0);
    assert_eq!(after.0, before.0, "split at bar 2: each note as it was");
    assert_eq!(after.1, before.1, "split at bar 2: each marking as it was");
    assert_eq!(records(&s), before.0.len(), "split at bar 2: a record a note, none for the mordent's");
    glue(&s, 0, 0);
    s.idle(3);
    let glued = reading(&s, 0);
    assert_eq!(glued.0, before.0, "glued again: each note as it was");
    assert_eq!(glued.1, before.1, "glued again: each marking as it was");
    assert_eq!(records(&s), before.0.len(), "glued again: a record a note, none for the trill's or the mordent's");
}

#[test]
fn an_item_copied_keeps_its_data() {
    let _one = alone();
    let s = prepared();
    // (REAPER's duplicate: a new item after it, its MIDI and all its data as they are, in its own ppq)
    let it = s.daw.items(s.track(0)).unwrap()[0].clone();
    let clip = it.take.unwrap().0;
    let (_, copy) = s.h.midi_item_new(s.track(0), it.pos + it.len, it.pos + 2.0 * it.len).unwrap();
    for (k, v) in s.h.clip_values(clip) { s.h.clip_set_bytes(copy, &k, &v); }
    set_notes(s.h, copy, &notes_of(s.h, clip));
    s.idle(3);
    assert_eq!(layer(&s, 0, 1), layer(&s, 0, 0), "a copy of an item: its written notes its own, as they were");
    assert_eq!((s.clip_data(0, 1, "spell"), s.clip_data(0, 1, "written")), (s.clip_data(0, 0, "spell"), s.clip_data(0, 0, "written")), "...its spellings, its staccato lengths");
}

#[test]
fn an_item_nobody_wrote() {
    let _one = alone();
    let s = edit_pushed(scale());
    let (_, clip) = s.h.midi_item_new(s.track(0), 4.0, 6.0).unwrap();
    set_notes(s.h, clip, &[n(0, 480, 88).vel(77)]);
    s.idle(3);
    assert_eq!(layer(&s, 0, 1), ["0:88:480:77"], "a new item with notes nobody wrote: in the score as it plays");
}

// ---- what's read again of a take ----
// A take's Score Editor data is kept between readings while only the editor changed anything (score_core/src/reads.rs):
// read again where it wrote, and all of it after anything else (an undo, another script: the change count moved)

#[test]
fn a_take_s_data_read_again() {
    let _one = alone();
    let line = |p: i32| run_of(0, 16, |_| p as i64);
    let s = edit(project(vec![track("Flute", vec![item(0.0, 8.0, &line(61))]), track("Oboe", vec![item(0.0, 8.0, &line(66))])]));
    s.idle(4);
    // (the first note's letter: 0 C# as read, 1 Db respelled)
    let step = |name: &str| {
        let t = (0..2).find(|&t| s.h.track_name(s.track(t)).unwrap() == name).unwrap();
        s.find(json!({})).into_iter().find(|h| h["ev"]["tick"] == 0 && h["staff"] == t + 1).map(|h| num(&h["note"]["step"]) as i64).unwrap_or(-9)
    };
    let reads = || s.daw.gets.replace(0);
    let outside = |t: usize, v: &str| { s.h.clip_set(s.clips(t)[0], &format!("{EXT}spell"), v); s.idle(3); };
    let first = step("Flute");
    outside(0, "0:61:1");
    let (out1, r_out) = (step("Flute"), reads());
    outside(0, "0:61:0");
    let out2 = step("Flute");
    reads();
    // (the editor's own write, in its own undo step)
    let undo = |op: &str, name: &str, flags: i32| unsafe { score_ffi::ScoreCore_Undo(c(op).as_ptr(), c(name).as_ptr(), flags) };
    let take = s.clips(0)[0];
    let n = s.h.change_count().unwrap();
    undo("begin", "", 0);
    s.h.clip_set(take, &format!("{EXT}spell"), "0:61:1");
    unsafe { score_ffi::ScoreCore_Reads(c"wrote".as_ptr(), take.0, n as i32) };
    undo("end", "Score Editor: respell", -1);
    s.idle(3);
    let (own, r_own) = (step("Flute"), reads());
    outside(1, "0:66:3");
    assert_eq!((first, out1, out2, own), (0, 1, 0, 1), "changed outside the editor: read; changed by the editor itself: read too");
    assert!(r_own < r_out, "...the other takes' kept: fewer reads ({r_own}, {r_out})");
    assert_eq!((step("Oboe"), step("Flute")), (3, 1));
}
