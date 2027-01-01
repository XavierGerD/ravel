//! Custom markings: free text on notes (kept with the take, its delimiters, percent signs and UTF-8 as written), the
//! project's dictionary of them and their playback effects (a staccato's, a pizzicato's, an fp's), the dictionary's
//! editor; a staccato, tenuto, accent or marcato written as text playing on until another of its kind or an Ordinary,
//! the signs written under it drawn alone; fingered tremolos between two notes.
use crate::common;
use common::edit::scale;
use common::*;

/// the flute's scale with the notation lanes off (its CCs the MIDI's as written: no profile renders them)
fn plain() -> Session { plain_with(scale()) }
fn plain_with(p: Project) -> Session {
    let mut p = p.setting("notation_lanes", "0");
    for n in &mut p.tracks[0].items[0].notes { n.vel = 100 }
    let s = Session::new(p);
    s.idle(3);
    s
}
fn custom_marks(s: &Session) -> Vec<Value> {
    s.front();
    let t = s.clips(0)[0];
    list(&lua(&unsafe { std::ffi::CStr::from_ptr(score_ffi::ScoreCore_TakeRead(t.0, c"custom_marks".as_ptr())) }.to_string_lossy()))
}
/// the notes (by index, from 0) selected in the MIDI, the others not
fn sel(s: &Session, which: &[usize]) {
    let mut v = s.notes();
    v.sort_by_key(|n| n.s);
    let v: Vec<N> = v.into_iter().enumerate().map(|(i, x)| N { sel: which.contains(&i), ..x }).collect();
    s.set_notes(0, 0, &v);
    s.idle(3);
}
fn texts(s: &Session) -> Vec<String> { s.texts().into_iter().map(|o| o.s).collect() }
/// the text marking at a tick selected and deleted, as its menu does
fn delete_text(s: &Session, tick: i64) {
    s.idle(3);
    let m = s.marks_of("text").into_iter().find(|m| num(&m["tick"]) == tick as f64).unwrap_or_else(|| panic!("no text at {tick}"));
    s.select_mark(&m);
    s.act("delete_mark", json!({}));
    s.idle(2);
}
/// each note's start and played length
fn played(s: &Session) -> Vec<(i64, i64)> { let mut v: Vec<(i64, i64)> = s.notes().iter().map(|n| (n.s, n.e - n.s)).collect(); v.sort(); v }
fn lengths(s: &Session) -> Vec<i64> { played(s).iter().map(|p| p.1).collect() }
/// the articulation signs drawn of these names: their ticks
fn signs(s: &Session, names: &[&str]) -> Vec<i64> {
    s.idle(3);
    let mut v: Vec<i64> = s.marks_of("artic").iter().filter(|m| names.contains(&m["name"].as_str().unwrap_or(""))).map(|m| num(&m["tick"]) as i64).collect();
    v.sort();
    v
}
fn dots(s: &Session) -> Vec<i64> { signs(s, &["staccato", "staccatissimo"]) }
fn custom(s: &Session, text: &str, effect: &str) { s.act("custom", json!({ "text": text, "effect": effect })); s.idle(2) }
fn artic(s: &Session, name: &str, cc: i32, v: i32) { s.act("artic", json!({ "name": name, "states": [[cc, v]] })); s.idle(2) }
/// a note put in by a letter at a tick
fn letter(s: &Session, tick: i64) {
    for (k, v) in [("caret", json!(tick)), ("caret_staff", json!(1)), ("last_pitch", json!(60))] { s.set(k, v) }
    s.act("letter", json!({ "letter": "c" }));
    s.idle(2);
}

#[test]
fn free_text() {
    let _one = alone();
    let s = plain();
    sel(&s, &[0, 1, 2]);
    let words = "sempre | 50% leggiero \u{2013} tr\u{e8}s";
    custom(&s, words, "none");
    let m = custom_marks(&s);
    assert!(m.len() == 3 && m.iter().all(|m| m["text"] == words), "custom text round-trips delimiters, percent signs, and UTF-8: {m:?}");
    assert!(texts(&s).contains(&words.to_string()), "it's drawn above the note");

    s.act("copy", json!({}));
    sel(&s, &[]);
    for (k, v) in [("input", json!(true)), ("caret", json!(3840)), ("caret_staff", json!(1))] { s.set(k, v) }
    s.act("paste", json!({}));
    s.set("input", json!(false));
    s.idle(2);
    let m = custom_marks(&s);
    let mut at: Vec<i64> = m.iter().map(|m| num(&m["ppq"]).round() as i64).collect();
    at.sort();
    assert!(at == [0, 960, 1920, 3840, 4800, 5760] && m.iter().all(|m| m["text"] == words), "copy/paste keeps the text and its notes: {m:?}");
    delete_text(&s, 0);
    let mut at: Vec<i64> = custom_marks(&s).iter().map(|m| num(&m["ppq"]).round() as i64).collect();
    at.sort();
    assert_eq!(at, [960, 1920, 3840, 4800, 5760], "custom markings can be deleted");
}

#[test]
fn the_dictionary() {
    let _one = alone();
    let s = plain_with(scale().data("custom_markings", "sempre%20staccato%20e%20leggiero|staccato\npizzicato|pizzicato"));
    s.note_menu_named(0, "Custom marking>Custom: sempre staccato e leggiero");
    s.note_menu_named(1, "Custom marking>Custom: pizzicato");
    let m = custom_marks(&s);
    let mut words: Vec<String> = m.iter().map(|m| str_of(&m["text"])).collect();
    words.sort();
    let effects: std::collections::HashSet<String> = m.iter().map(|m| str_of(&m["effect"])).collect();
    assert_eq!((s.lane(0, 15).iter().map(|c| c.1).collect::<Vec<_>>(), s.lane(0, 18).iter().map(|c| c.1).collect::<Vec<_>>()), (vec![3], vec![12]),
               "a dictionary entry applies its articulation and technique to its note (a staccato text stays on until a Legato)");
    assert!(words == ["pizzicato", "sempre staccato e leggiero"] && effects == ["pizzicato", "staccato"].map(String::from).into(), "{m:?}");
    drop(s);

    let s = plain_with(scale().data("custom_markings", "sempre%20fp|fp"));
    s.note_menu_named(1, "Custom marking>Custom: sempre fp");
    s.idle(1);
    let t = s.marks_of("text");
    assert_eq!((s.lane(0, 11).iter().map(|c| c.1).collect::<Vec<_>>(), s.marks_of("dyn").len(), t.len(), str_of(&t[0]["label"])), (vec![127, 127, 49], 0, 1, "sempre fp".into()),
               "an fp's entry: drawn as its text, no dynamic drawn twice");
    drop(s);

    let s = plain();
    s.type_in("largo | senza");
    s.win(|w| w.menus = [Pick::from("Technique and marking dictionary..."), Pick::At(1), Pick::At(1)].into());
    s.tab_menu("score", "Technique and marking dictionary...");
    s.win(|w| w.menus.clear());
    s.win(|w| w.input = None);
    assert_eq!(s.data("custom_markings"), "largo %7C senza|none", "the dictionary's editor saves free text, escaped, with no playback effect");
    let menu = s.menu_text(s.heads()[1]);
    assert!(menu_index(&menu, "Custom marking>Custom: largo / senza").is_some(), "...the entry on the note menu: {menu}");
}

trait NoteMenu { fn note_menu_named(&self, i: usize, pick: &str); }
impl NoteMenu for Session { fn note_menu_named(&self, i: usize, pick: &str) { self.menu(self.heads()[i], pick); self.idle(1) } }

#[test]
fn a_staccato_written_as_text() {
    let _one = alone();
    let s = plain();
    sel(&s, &[0, 1]);
    custom(&s, "sempre stacc.", "staccato");
    let m = custom_marks(&s);
    assert_eq!(m.iter().map(|m| (num(&m["ppq"]).round() as i64, str_of(&m["text"]), str_of(&m["effect"]))).collect::<Vec<_>>(), [(0, "sempre stacc.".into(), "staccato".into())],
               "a staccato text goes on the first selected note only");
    assert!(s.lane(0, 15) == [(0, 3)] && lengths(&s).iter().all(|b| *b == 480) && dots(&s).is_empty(), "every note after it plays staccato, drawn without dots: {:?}", played(&s));
    assert!(texts(&s).contains(&"sempre stacc.".into()), "the text drawn");
    sel(&s, &[2]);
    artic(&s, "staccato", 15, 3);
    assert!(dots(&s) == [1920] && played(&s)[2] == (1920, 480), "a dot written under it is drawn (and only that one)");
    sel(&s, &[5]);
    custom(&s, "legato", "legato");
    assert!(lengths(&s) == [480, 480, 480, 480, 480, 960, 960, 960] && dots(&s) == [1920] && *s.lane(0, 15).last().unwrap() == (4799, 0),
            "a legato marking ends it: the notes after it play their whole value: {:?} {:?}", played(&s), s.lane(0, 15));
    sel(&s, &[6]);
    artic(&s, "staccato", 15, 3);
    assert!(dots(&s) == [1920, 5760] && played(&s)[6] == (5760, 480), "after the legato marking a staccato note shows its dot as usual");
    letter(&s, 960);
    assert!(played(&s).iter().filter(|p| p.0 == 960).eq([(960, 480)].iter()) && dots(&s) == [1920, 5760], "a note written inside the text plays staccato, without a dot: {:?}", played(&s));
    delete_text(&s, 4800);
    assert!(lengths(&s) == [480; 8] && dots(&s) == [1920, 5760], "the legato marking deleted: the staccato text runs on: {:?}", played(&s));
    delete_text(&s, 0);
    assert!(lengths(&s) == [960, 960, 480, 960, 960, 960, 480, 960] && dots(&s) == [1920, 5760], "the staccato text deleted: its notes their whole value, the written dots stay: {:?}", played(&s));
    drop(s);

    // (dragged to another note: the notes before it there play their whole value again)
    let s = plain();
    sel(&s, &[0]);
    custom(&s, "stacc.", "staccato");
    let m = s.marks(json!({})).into_iter().find(|m| m["label"] == "stacc.").unwrap();
    let from = s.mark_center(&m);
    let to = s.hit_center(&s.hit(3840, 79));
    s.drag(from, (to.0, from.1));
    let m = custom_marks(&s);
    assert!(lengths(&s) == [960, 960, 960, 960, 480, 480, 480, 480] && dots(&s).is_empty() && m.iter().map(|m| (num(&m["ppq"]).round() as i64, num(&m["pitch"]) as i32)).eq([(3840, 79)]),
            "dragged to another note: its effect there: {:?} {m:?}", played(&s));
}

/// what each of the 8 notes plays with on a controller
fn state(s: &Session, cc: i32) -> Vec<i32> { let l = s.lane(0, cc); (0..8).map(|i| l.iter().filter(|c| c.0 <= i * Q + 2).map(|c| c.1).last().unwrap_or(0)).collect() }

#[test]
fn tenuto_accent_marcato_as_text() {
    let _one = alone();
    for (effect, cc, v) in [("tenuto", 24, 1), ("accent", 25, 8), ("marcato", 25, 9)] {
        let s = plain();
        let text = |note: usize, words: &str, e: &str| { sel(&s, &[note]); custom(&s, words, e) };
        let sign = |note: usize| { sel(&s, &[note]); artic(&s, effect, cc, v) };
        let at = |t: Vec<i64>| t.iter().map(|t| t / Q).collect::<Vec<_>>();
        text(2, "sempre", effect);
        assert!(state(&s, cc) == [0, 0, v, v, v, v, v, v] && signs(&s, &[effect]).is_empty() && texts(&s).contains(&"sempre".into()),
                "{effect} as text: its note and every one after it play so, drawn without the sign: {:?}", state(&s, cc));
        sign(4);
        assert_eq!((state(&s, cc), at(signs(&s, &[effect]))), (vec![0, 0, v, v, v, v, v, v], vec![4]), "...{effect} written on a note there by hand: drawn on that one");
        text(6, "ord.", "ordinary");
        assert_eq!((state(&s, cc), at(signs(&s, &[effect]))), (vec![0, 0, v, v, v, v, 0, 0], vec![4]), "...an Ordinary ends it");
        sign(7);
        assert_eq!((state(&s, cc), at(signs(&s, &[effect]))), (vec![0, 0, v, v, v, v, 0, v], vec![4, 7]), "...the sign on a note after that: drawn as usual");
        letter(&s, 2880);
        assert_eq!((state(&s, cc), at(signs(&s, &[effect]))), (vec![0, 0, v, v, v, v, 0, v], vec![4, 7]), "...a note written inside it plays so, without the sign");
        delete_text(&s, 5760);
        assert_eq!((state(&s, cc), at(signs(&s, &[effect]))), (vec![0, 0, v, v, v, v, v, v], vec![4, 7]), "...the Ordinary deleted: it runs on");
        delete_text(&s, 1920);
        assert_eq!((state(&s, cc), at(signs(&s, &[effect]))), (vec![0, 0, 0, 0, v, 0, 0, v], vec![4, 7]), "...the text deleted: the signs written stay, alone");
    }

    let s = plain();
    let text = |note: usize, words: &str, e: &str| { sel(&s, &[note]); custom(&s, words, e) };
    for (note, words, e) in [(0, "stacc.", "staccato"), (1, "accentato", "accent"), (2, "ten.", "tenuto"), (4, "legato", "legato"), (5, "marcato", "marcato"), (6, "ord.", "ordinary")] { text(note, words, e) }
    assert!([15, 24, 25].map(|cc| state(&s, cc)) == [vec![3, 3, 3, 3, 0, 0, 0, 0], vec![0, 0, 1, 1, 1, 1, 0, 0], vec![0, 8, 8, 8, 8, 9, 0, 0]] && signs(&s, &["accent", "marcato"]).is_empty(),
            "three kinds side by side: a Legato ends the staccato alone, a Marcato takes the accent's place, an Ordinary ends them all: {:?}", [15, 24, 25].map(|cc| state(&s, cc)));
    assert_eq!(lengths(&s), [480, 480, 480, 480, 960, 960, 960, 960], "...only the staccato shortens its notes");
    text(6, "tutti acc.", "accent");
    let mut there: Vec<String> = custom_marks(&s).iter().filter(|m| num(&m["ppq"]).round() as i64 == 5760).map(|m| str_of(&m["text"])).collect();
    there.sort();
    assert!(there == ["ord.", "tutti acc."] && [15, 24, 25].map(|cc| state(&s, cc)[6..].to_vec()) == [vec![0, 0], vec![0, 0], vec![8, 8]], "an accent text on the Ordinary's note: both there, only accents after it");
    let n = s.undo().len();
    text(3, "ord.", "ordinary");
    assert_eq!(s.undo().len(), n + 1, "...one undo step for a text of several kinds");
    sel(&s, &[5]);
    s.act("artic", json!({ "name": "clear articulations", "states": [[15, 0], [24, 0], [25, 0]] }));
    assert_eq!((state(&s, 25), signs(&s, &["marcato"])), (vec![0, 8, 8, 0, 0, 0, 8, 8], vec![]), "articulations cleared on a note under a text: that note alone plain");
}

// ---- fingered tremolos: kept on the first note (CC102 4 to 6), both written twice as long, played in turn ----

fn tremolos(s: &Session) -> Vec<i64> { signs(s, &["tremolo"]).iter().map(|t| t / Q).collect() }
/// what each note plays with on CC102: the notation lanes' store (on), else the MIDI's
fn trem_lane(s: &Session) -> Vec<i32> {
    let kept = s.clip_data(0, 0, "lanes");
    let mut ev: Vec<(i64, i32)> = kept.split(' ').filter(|w| w.starts_with("102:")).map(|w| { let f: Vec<&str> = w.split(':').collect(); (f[2].parse().unwrap(), f[3].parse().unwrap()) }).collect();
    ev.sort();
    if ev.is_empty() { ev = s.lane(0, 102) }
    (0..8).map(|i| ev.iter().filter(|c| c.0 <= i * Q + 2).map(|c| c.1).last().unwrap_or(0)).collect()
}
/// the notes at these quarters selected, alone
fn pick(s: &Session, at: &[i64]) { let v: Vec<N> = s.notes().into_iter().map(|x| N { sel: at.iter().any(|q| x.s == q * Q), ..x }).collect(); s.set_notes(0, 0, &v); s.idle(3) }
fn trem(s: &Session, v: i32, at: &[i64]) { pick(s, at); artic(s, "tremolo", 102, v) }
fn chosen(s: &Session) -> Vec<i64> { let mut v: Vec<i64> = s.notes().iter().filter(|n| n.sel).map(|n| n.s / Q).collect(); v.sort(); v }
/// the pitch at each quarter
fn first(s: &Session) -> Vec<Option<i32>> { let n = s.notes(); (0..8).map(|i| n.iter().find(|x| x.s == i * Q).map(|x| x.p)).collect() }
fn controllers(s: &Session, of: impl Iterator<Item = i32>) -> bool { of.into_iter().any(|k| !s.lane(0, k).is_empty()) }

#[test]
fn fingered_tremolos() {
    let _one = alone();
    // (the notation lanes on and Sample's profile, as in REAPER)
    let mut p = scale();
    p.tracks[0] = p.tracks[0].clone().data("midi_profile", "Sample");
    let s = Session::new(p);
    s.idle(3);
    let notes = first(&s);
    let n = s.undo().len();
    trem(&s, 6, &[0, 1]);
    assert_eq!((trem_lane(&s), tremolos(&s), chosen(&s), s.undo().len() - n), (vec![6, 0, 0, 0, 0, 0, 0, 0], vec![0], vec![0, 1], 1),
               "Fingered tremolo on two notes: kept on the first, drawn once, both still selected, one undo step");
    let now = s.notes();
    let mut under: Vec<(i64, i32)> = now.iter().filter(|x| x.s < Q).map(|x| (x.s, x.p)).collect();
    under.sort();
    assert!(first(&s) == notes && under.len() > 4 && under.iter().enumerate().all(|(k, x)| x.1 == [72, 74][k % 2]) && !controllers(&s, std::iter::once(102).chain(104..110)),
            "...played: the two in turn, the notes at their places as they were, none of it left to a controller: {under:?}");
    trem(&s, 5, &[2]);
    assert_eq!((trem_lane(&s), tremolos(&s), chosen(&s)), (vec![6, 0, 5, 0, 0, 0, 0, 0], vec![0, 2], vec![2]), "...on one note: with the one after it");
    trem(&s, 4, &[4, 5, 6, 7]);
    assert_eq!((trem_lane(&s), tremolos(&s)), (vec![6, 0, 5, 0, 4, 0, 4, 0], vec![0, 2, 4, 6]), "...on four notes: two pairs");
    trem(&s, 0, &[1]);
    assert_eq!((trem_lane(&s), tremolos(&s)), (vec![0, 0, 5, 0, 4, 0, 4, 0], vec![2, 4, 6]), "None on a pair's second note: gone");
    trem(&s, 2, &[3]);
    assert_eq!((trem_lane(&s), tremolos(&s)), (vec![0, 0, 0, 2, 4, 0, 4, 0], vec![3, 4, 6]), "...an ordinary tremolo on a pair's second note: that alone");
    pick(&s, &[5]);
    s.act("steps", json!({ "by": 1 }));
    s.keys(&[UP]);
    let p5 = first(&s)[5];
    let pair: std::collections::HashSet<i32> = s.notes().iter().filter(|x| (3840..5760).contains(&x.s)).map(|x| x.p).collect();
    assert!(p5.is_some() && p5 != notes[5] && pair == [notes[4].unwrap(), p5.unwrap()].into(), "...the second note moved: the tremolo goes to its new pitch: {pair:?}");
    let (before, n) = (trem_lane(&s), s.undo().len());
    trem(&s, 5, &[7]);
    assert_eq!((trem_lane(&s), s.undo().len() - n), (before.clone(), 0), "...on the last note, with none after it: nothing done");
    trem(&s, 5, &[3]);
    assert_eq!(trem_lane(&s), before, "...on a bar's last note: not over the barline");
}

#[test]
fn a_fingered_tremolo_by_the_mouse() {
    let _one = alone();
    let s = plain();
    trem(&s, 6, &[0]);
    let strokes = |s: &Session, at: i64| { s.idle(3); let m = s.marks_of("artic").into_iter().find(|m| m["name"] == "tremolo" && num(&m["tick"]) == (at * Q) as f64)?; Some(s.mark_center(&m)) };
    let at = strokes(&s, 0).expect("its strokes");
    s.drag(at, (s.heads()[2].0, at.1));
    assert_eq!((trem_lane(&s), tremolos(&s)), (vec![0, 0, 6, 0, 0, 0, 0, 0], vec![2]), "a fingered tremolo's strokes dragged to another note: from it to the one after");
    s.click(strokes(&s, 2).unwrap_or(at));
    s.keys(&[DELETE]);
    assert_eq!((trem_lane(&s), tremolos(&s)), (vec![0; 8], vec![]), "...clicked and deleted: gone");
    assert!(!controllers(&s, 104..110), "...nothing left of it in the MIDI");
}
