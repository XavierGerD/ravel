//! Notes put in by note input, without the window's mouse (core/score_core/src/input_acts.rs): a typed note over what
//! was there, one of voice 2 added, a grace note, a rest, a note far from any item. And lengths and ties across items
//! (value_acts.rs): a tie into the next item, a value running into it.
use crate::common;
use common::*;

/// a track's items and their notes ("pos+len[ unlooped] start-end:pitch[v2][*]"), the undo steps since, its grace notes
fn done(s: &Session, steps: usize) -> String {
    let mut o: Vec<String> = s.h.items(s.track(0)).unwrap().iter().map(|it| {
        let (clip, _) = it.take.unwrap();
        let mut l: Vec<String> = notes_of(s.h, clip).iter().map(|x| format!("{}-{}:{}{}{}", x.s, x.e, x.p, if x.chan == 1 { "v2" } else { "" }, if x.sel { "*" } else { "" })).collect();
        l.sort();
        format!("{}+{}{} {}", it.pos, it.len, if it.loop_src == 0.0 { " unlooped" } else { "" }, l.join(" "))
    }).collect();
    o.extend(s.undo()[steps..].iter().map(|n| format!("Score Editor: {n}")));
    let grace = s.clip_data(0, 0, "grace");
    o.join("; ") + &if grace.is_empty() { String::new() } else { format!("; grace {grace}") }
}
/// note input on the staff from a tick, a value, a voice, a grace note next: then a letter's act, or a rest's
fn enter(s: &Session, tick: i64, ticks: i64, voice: Option<i64>, grace: bool, act: &str, facts: Value) {
    for (k, v) in [("input", json!(true)), ("caret", json!(tick)), ("caret_staff", json!(1)), ("dur", json!(ticks)), ("dots", json!(0)), ("last_pitch", facts.get("pitch").cloned().unwrap_or(json!(72))),
                   ("tuplet", Value::Null), ("voice", voice.map_or(Value::Null, |v| json!(v))), ("grace_next", json!(grace))] { s.set(k, v) }
    s.act(act, facts);
    assert_eq!(s.message(), None);
}

#[test]
fn notes_put_in() {
    let _one = alone();
    let letter = |l: &str, p: i32| json!({ "letter": l, "pitch": p });
    let cases: [(&str, &dyn Fn(&Session), &str); 5] = [
        ("a letter's note over what was there", &|s| enter(s, 480, 960, None, false, "letter", letter("e", 64)), "0+2 0-480:60 480-1440:64*; Score Editor: insert note"),
        ("one of voice 2 added to what's there", &|s| enter(s, 480, 960, Some(2), false, "letter", letter("e", 64)), "0+2 0-960:60 480-1440:64v2* 960-1920:62; Score Editor: insert note"),
        ("a grace note before the caret", &|s| enter(s, 960, 960, None, true, "letter", letter("e", 64)), "0+2 0-960:60 840-960:64* 960-1920:62; Score Editor: grace note; grace 840:a"),
        ("a rest", &|s| enter(s, 480, 480, None, false, "rest", json!({})), "0+2 0-480:60 960-1920:62; Score Editor: rest"),
        ("a note far from any item: a new item over its bar (QN 40 to 44), unlooped", &|s| enter(s, 41 * Q, 480, None, false, "letter", letter("g", 67)),
         "0+2 0-960:60 960-1920:62; 20+2 unlooped 960-1440:67*; Score Editor: insert note"),
    ];
    for (what, f, want) in cases {
        let s = Session::new(project(vec![track("Violin", vec![item(0.0, 2.0, &[n(0, Q, 60).vel(90), n(Q, 2 * Q, 62).vel(90)])])]));
        s.idle(2);
        let looped = s.h.items(s.track(0)).unwrap()[0].id;
        s.h.item_set(looped, "B_LOOPSRC", 1.0);
        let steps = s.undo().len();
        f(&s);
        assert_eq!(done(&s, steps), want, "{what}");
    }
}

/// a piano's two items of two seconds one after the other (QN 0 to 4, 4 to 8)
fn two_items(first: &[N], second: &[N]) -> Session {
    let s = Session::new(project(vec![track("Piano", vec![item(0.0, 2.0, first), item(2.0, 2.0, second)])]));
    s.idle(3);
    s
}
/// each item's notes and length, and the last undo step
fn items(s: &Session) -> String {
    let mut o: Vec<String> = s.h.items(s.track(0)).unwrap().iter().map(|it| {
        let l: Vec<String> = notes_of(s.h, it.take.unwrap().0).iter().map(|x| format!("{}-{}:{}", x.s, x.e, x.p)).collect();
        format!("{} len {}", l.join(" "), it.len)
    }).collect();
    o.push(s.undo().last().map_or(String::new(), |n| format!("Score Editor: {n}")));
    o.join(" | ")
}
fn act(s: &Session, name: &str, facts: Value) { s.act(name, facts); s.idle(2) }

#[test]
fn lengths_and_ties_across_items() {
    let _one = alone();
    let s = two_items(&[n(3 * Q, 4 * Q, 60).vel(90).sel()], &[n(0, Q, 60).vel(90), n(Q, 2 * Q, 62).vel(90)]);
    act(&s, "tie", json!({}));
    assert_eq!(items(&s), "2880-4800:60 len 2.5 | 960-1920:62 len 2 | Score Editor: tie", "a tie into the next item: it made longer, the tied note in it");
    let s = two_items(&[n(3 * Q, 4 * Q, 60).vel(90).sel()], &[]);
    act(&s, "value", json!({ "dur": 1920 }));
    let said = s.notice().unwrap_or_default();
    assert!(items(&s).starts_with("2880-4800:60 len 2 |") && said.starts_with("The new value runs into the next item"), "a value running into the next item: as long as it was, said: {} {said}", items(&s));
    // (an 8th tied to a half over beat 3: that one selected on its own, made a whole)
    let s = two_items(&[n(1440, 4 * Q, 60).vel(90).sel()], &[]);
    let ticks: Vec<i64> = s.find(json!({})).iter().map(|h| h["ev"]["tick"].as_i64().unwrap()).collect();
    assert_eq!(ticks, [1440, 1920]);
    s.set("piece_tick", json!(1920));
    s.idle(2);
    act(&s, "value", json!({ "dur": 3840 }));
    let said = s.notice().unwrap_or_default();
    assert!(items(&s).starts_with("1440-5760:60 len 2 |") && said.starts_with("The new value runs into the next item"), "a tied note's last piece's: the same: {} {said}", items(&s));
}

#[test]
fn a_dot_pressed_again_taken_off() {
    let _one = alone();
    // (a dotted quarter selected: the palette's dot takes it off, then puts it back; the double dot over it: double-dotted)
    let s = two_items(&[n(0, 1440, 60).vel(90).sel()], &[]);
    let press = |name: &str| act(&s, "value", json!({ "dots": name, "toggle": true }));
    press("single-dot");
    assert!(items(&s).starts_with("0-960:60 len 2 |"), "the dot pressed on a dotted note: off: {}", items(&s));
    press("single-dot");
    assert!(items(&s).starts_with("0-1440:60 len 2 |"), "pressed again: on: {}", items(&s));
    press("double-dot");
    assert!(items(&s).starts_with("0-1680:60 len 2 |"), "the double dot: double-dotted: {}", items(&s));
    assert_eq!((num(&s.st()["dots"]), num(&s.st()["dur"])), (0.0, 960.0), "what's entered next as it was: no dot");
}

/// the palette's dot on an undotted note selected: that note dotted, not what's entered next
#[test]
fn a_dot_on_a_note_selected_not_kept_for_the_next() {
    let _one = alone();
    let s = two_items(&[n(0, 960, 60).vel(90).sel()], &[]);
    s.palette(1, 5, 1);
    assert!(items(&s).starts_with("0-1440:60 len 2 |"), "the note dotted: {}", items(&s));
    assert_eq!(num(&s.st()["dots"]), 0.0, "the dot not on after it");
    s.keys(&[ESC]);
    s.palette(1, 5, 1);
    assert_eq!(num(&s.st()["dots"]), 1.0, "nothing selected: the dot on for what's entered next");
}

// ---- an item trimmed in the DAW, then made longer by the editor ----
// Dragging an item's end in, REAPER keeps the MIDI past it in the take: the score no longer shows it. An edit that
// makes the item longer again (a note put in past its end, a longer value, a bar put in) leaves only what the edit
// puts there: what was hidden goes (edits::uncover), and doesn't come back in the item or the score.

/// a violin's item of so many bars (two seconds each), its end dragged in to QN `to`
fn trimmed(bars: f64, notes: &[N], to: f64) -> Session { trimmed_in(project(vec![track("Violin", vec![item(0.0, 2.0 * bars, notes)])]), to) }
/// ...the first item of a project's first track
fn trimmed_in(p: Project, to: f64) -> Session {
    let s = Session::new(p);
    s.idle(2);
    let it = s.h.items(s.track(0)).unwrap()[0].id;
    s.h.item_set(it, "D_LENGTH", to / 2.0);
    s.idle(2);
    s
}
/// the track's items ("pos+len" and their take's notes "start-end:pitch", v2 on channel 2), and the score's notes ("tick:pitch")
fn kept(s: &Session) -> String {
    let items: Vec<String> = s.h.items(s.track(0)).unwrap().iter().map(|it| {
        let mut l: Vec<(i64, i32, String)> = notes_of(s.h, it.take.unwrap().0).iter()
            .map(|x| (x.s, x.p, format!("{}-{}:{}{}", x.s, x.e, x.p, if x.chan == 1 { "v2" } else { "" }))).collect();
        l.sort();
        format!("{}+{} {}", it.pos, it.len, l.into_iter().map(|x| x.2).collect::<Vec<_>>().join(" "))
    }).collect();
    s.front();
    let r = ask(unsafe { score_ffi::ScoreCore_SourceNotes(s.track(0).0) }, "ScoreCore_SourceNotes");
    let score: Vec<String> = list(&r).iter().map(|n| format!("{}:{}", num(&n["s"]).round(), num(&n["p"]).round())).collect();
    format!("{} | score {}", items.join("; "), score.join(" "))
}

#[test]
fn a_trimmed_item_made_longer() {
    let _one = alone();
    let letter = |l: &str, p: i32| json!({ "letter": l, "pitch": p });
    let bar = quarters(0, &[60, 62, 64, 65]);
    let s = trimmed(1.0, &bar, 2.0);
    assert_eq!(kept(&s), "0+1 0-960:60 960-1920:62 1920-2880:64 2880-3840:65 | score 0:60 960:62", "trimmed: its MIDI past the end kept, not on the score");
    enter(&s, 2 * Q, Q, None, false, "letter", letter("g", 67));
    s.idle(2);
    assert_eq!(kept(&s), "0+2 0-960:60 960-1920:62 1920-2880:67 | score 0:60 960:62 1920:67", "a note typed past the end: the item to its bar's end, only that note in it");
    drop(s);

    let s = trimmed(1.0, &bar, 2.0);
    enter(&s, 2 * Q, Q, Some(2), false, "letter", letter("g", 67));
    s.idle(2);
    assert_eq!(kept(&s), "0+2 0-960:60 960-1920:62 1920-2880:67v2 | score 0:60 960:62 1920:67", "one of voice 2, which joins what's there: not what was hidden there");
    drop(s);

    let s = trimmed(2.0, &quarters(0, &[60, 62, 64, 65, 67, 69, 71, 72]), 2.0);
    enter(&s, 5 * Q, Q, None, false, "letter", letter("g", 67));
    s.idle(2);
    assert_eq!(kept(&s), "0+4 0-960:60 960-1920:62 4800-5760:67 | score 0:60 960:62 4800:67", "a bar later: the item two bars long again, the new note alone in them");
    drop(s);

    let s = trimmed(1.0, &[n(0, Q, 60), n(Q, 3 * Q, 62), n(3 * Q, 4 * Q, 64)], 2.0);
    enter(&s, 3 * Q, Q, None, false, "letter", letter("g", 67));
    s.idle(2);
    assert_eq!(kept(&s), "0+2 0-960:60 960-1920:62 2880-3840:67 | score 0:60 960:62 2880:67", "a note held past the end: it still ends there");
    drop(s);

    // (a dynamic at the start; a softer one and a modulation hidden past the end)
    let ccs = [cc(0, 11, 90), cc(2880, 11, 20), cc(2880, 1, 64)];
    let with = |lanes: &str| project(vec![track("Violin", vec![item(0.0, 2.0, &bar).ccs(&ccs)])]).setting("notation_lanes", lanes);
    let s = trimmed_in(with("0"), 2.0);
    enter(&s, 2 * Q, Q, None, false, "letter", letter("g", 67));
    s.idle(2);
    assert_eq!((s.ccs_of(0, 11), s.ccs_of(0, 1)), (vec![cc(0, 11, 90)], vec![]), "the controller events hidden there: gone too (the lanes off: from the MIDI)");
    drop(s);
    let s = trimmed_in(with("1"), 2.0);
    enter(&s, 2 * Q, Q, None, false, "letter", letter("g", 67));
    s.idle(2);
    let lanes = s.clip_data(0, 0, "lanes");
    assert!(lanes.ends_with(" 11:0:0:90:0") && s.ccs_of(0, 11).iter().chain(&s.ccs_of(0, 1)).all(|c| c.t < 2880),
            "...the lanes on: from the notation lanes too, the dynamic before the end kept: {lanes:?} {:?}", s.ccs_of(0, 11));
}

#[test]
fn a_trimmed_item_s_value_and_bar() {
    let _one = alone();
    let s = trimmed(1.0, &[n(0, Q, 60), n(Q, 2 * Q, 62).sel(), n(2 * Q, 3 * Q, 64), n(3 * Q, 4 * Q, 65)], 2.0);
    act(&s, "value", json!({ "dur": 2 * Q }));
    assert_eq!((kept(&s), s.notice()), ("0+2 0-960:60 960-2880:62 | score 0:60 960:62".into(), None),
               "a value longer than the trimmed item: it made longer, the notes it hid no bar to it, and gone");
    drop(s);

    let s = trimmed(2.0, &quarters(0, &[60, 61, 62, 63, 64, 65, 66, 67]), 4.0);
    s.h.set_edit_cursor(1.0, false, false);
    s.idle(1);
    s.act("insert_bar", json!({}));
    s.idle(3);
    assert_eq!(kept(&s), "0+4 0-960:60 960-1920:61 1920-2880:62 2880-3840:63 | score 0:60 960:61 1920:62 2880:63",
               "a bar put in where the trimmed item ends: it a bar longer, the bar empty");
}

/// a note typed far past the score's end: shown once the bars it adds are laid out, not where the score ended
/// before it (the caret's line found in the layout as it was)
#[test]
fn a_note_typed_kept_in_view() {
    let _one = alone();
    let s = Session::new(project(vec![track("Violin", vec![item(0.0, 2.0, &[n(0, Q, 60), n(Q, 2 * Q, 62)])])]).size(900.0, 500.0));
    s.idle(3);
    for (k, v) in [("input", json!(true)), ("caret", json!(160 * Q)), ("caret_staff", json!(1)), ("dur", json!(Q)), ("dots", json!(0))] { s.set(k, v) }
    let before = s.placed().systems().len();
    s.typed("g");
    assert!(s.placed().systems().len() > before, "the bars up to it laid out on more lines");
    let hits = s.find(json!({ "staff": 1, "ids": true }));
    let (x, y) = s.hit_center(hits.last().unwrap());
    let v = s.view();
    let at = |k: &str| num(&v[k]);
    assert!(x > at("gutter") && x < at("w") && y > at("toolbar") && y < at("h"), "the note in view: {x} {y} in {v}");
}

/// the palette's rest with nothing selected: note input with rests, the note under the mouse a rest of the value
/// picked, a click's a rest there; the rest again: notes again
#[test]
fn rests_put_in_by_the_mouse() {
    let _one = alone();
    let s = Session::new(project(vec![track("Violin", vec![item(0.0, 2.0, &[n(0, Q, 60).vel(90), n(Q, 2 * Q, 62).vel(90)])])]).setting("page", "1"));
    s.idle(3);
    let steps = s.undo().len();
    s.palette(1, 4, 2);
    let st = s.st();
    assert!(st["input"] == true && st["rest_next"] == true, "note input started with rests: {}", st["rest_next"]);
    s.set("dur", json!(Q / 2));
    // (the window's place of the two notes' heads; an 8th's between them)
    let heads: Vec<P> = s.find(json!({ "staff": 1, "ids": true })).iter().map(|h| s.hit_center(h)).collect();
    let at = |t: f64| (heads[0].0 + (heads[1].0 - heads[0].0) * t / 960.0, heads[0].1);
    s.mouse(at(480.0), 0);
    s.idle(2);
    assert!(s.win(|w| w.overlay.contains(&hex("Rest"))), "the hint a rest's");
    s.click(at(480.0));
    assert_eq!(done(&s, steps), "0+2 unlooped 0-480:60 960-1920:62; Score Editor: rest", "an 8th rest where it was clicked");
    assert_eq!(num(&s.st()["caret"]), 960.0, "the caret after it");
    s.palette(1, 4, 2);
    assert_eq!(s.st()["rest_next"], false, "notes again");
    s.click(at(960.0));
    assert!(done(&s, steps).contains("960-1440:") && s.undo().last().unwrap() == "insert note", "a note clicked in: {}", done(&s, steps));
}

/// a rest put in where there's rest already (an empty bar): kept at its value, the bar's rest cut at it; the next
/// one after it, the same
#[test]
fn a_rest_in_an_empty_bar() {
    let _one = alone();
    let s = common::edit::edit(flute(8.0, &[n(0, Q, 72), n(Q, 2 * Q, 74), n(2 * Q, 3 * Q, 76), n(3 * Q, 4 * Q, 77)]));
    let rests = |s: &Session| s.marks_of("rest").iter().map(|m| (num(&m["tick"]) as i64, num(&m["t2"]) as i64)).filter(|r| r.0 < 8 * Q).collect::<Vec<_>>();
    assert_eq!(rests(&s), [(4 * Q, 8 * Q)], "the second bar's one rest");
    enter(&s, 4 * Q, Q, None, false, "rest", json!({}));
    s.idle(3);
    assert_eq!(rests(&s), [(4 * Q, 5 * Q), (5 * Q, 6 * Q), (6 * Q, 8 * Q)], "a quarter rest, the rest of the bar as ever");
    assert_eq!(s.track_data(0, "marks_dy"), format!("restv:{}:1={Q};", 4 * Q));
    assert_eq!((num(&s.st()["caret"]), s.last_undo().as_str()), (5.0 * Q as f64, "rest"), "the caret after it, one undo step");
    enter(&s, 5 * Q, Q / 2, None, false, "rest", json!({}));
    s.idle(3);
    assert_eq!(rests(&s)[..3], [(4 * Q, 5 * Q), (5 * Q, 5 * Q + Q / 2), (5 * Q + Q / 2, 6 * Q)], "an 8th after it");
}
