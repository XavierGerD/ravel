//! Bars added or removed outside the editor: the repeats, the keys and the breaks move with the music, and what's kept
//! by time (clefs, 8va lines, lyrics, slurs, markings moved or hidden, tempo texts), with no undo step of the editor's;
//! undone and redone in the host, back and forth. And the editor's own bar put in.
use crate::common;
use common::*;

/// eight bars of two seconds, an item each four bars, a whole note a bar; an oboe with the last four; a repeat over bars
/// 4 and 5, keys and a break by bar
fn session() -> Session { session_with(|p| p) }
fn session_with(more: impl FnOnce(Project) -> Project) -> Session {
    let it = |at: usize, k: usize| item(at as f64 * 2.0, k as f64 * 2.0, &(0..k as i64).map(|b| n(b * 4 * Q, (b + 1) * 4 * Q, 72 + b as i32).vel(100)).collect::<Vec<_>>());
    let mut p = project(vec![track("Flute", vec![it(0, 4), it(4, 4)]), track("Oboe", vec![it(4, 4)])]);
    p = p.data("keys", "2:1;5:-2").data("breaks", "5:line");
    let s = Session::new(more(p));
    s.idle(3);
    s.act("repeat_sign", json!({ "what": "both", "m1": 4, "m2": 5 }));
    s.idle(2);
    s
}
fn kept(s: &Session) -> (String, String, String) { (s.data("repeats"), s.data("keys"), s.data("breaks")) }
fn owned(t: (&str, &str, &str)) -> (String, String, String) { (t.0.into(), t.1.into(), t.2.into()) }
fn clear_notice(s: &Session) { call!(ScoreCore_EditorSay, json!({ "id": s.id, "op": "clear_notice", "yes": false })); }
/// every item from t on moved by d seconds (but a track's), as the host does it: no step of the editor's
fn shift(s: &Session, t: f64, d: f64, but: Option<usize>) -> String {
    clear_notice(s);
    for k in (0..2).filter(|k| Some(*k) != but) {
        for i in s.h.items(s.track(k)).unwrap() { if i.pos >= t - 1e-9 { s.h.item_set(i.id, "D_POSITION", i.pos + d); } }
    }
    s.idle(3);
    s.notice().unwrap_or_default()
}
/// bars 5 and 6 taken out: each last item cut there, its rest moved back (the start of its MIDI 2 bars before it), or put
/// back (its length, no offset)
fn cut(s: &Session, len: f64, offs_qn: f64) {
    clear_notice(s);
    for k in 0..2 {
        let it = *s.h.items(s.track(k)).unwrap().last().unwrap();
        s.h.item_set(it.id, "D_LENGTH", len);
        s.h.clip_value_set(it.take.unwrap().0, "D_STARTOFFS", s.h.qn_time(offs_qn).unwrap());
    }
    s.idle(3);
}
fn steps(s: &Session) -> usize { s.undo().len() }
fn mirror(s: &Session) -> String { s.h.track_get(s.h.master_track().unwrap(), &format!("{EXT}layout_state")).unwrap_or_default() }

#[test]
fn bars_put_in_and_taken_out_outside_the_editor() {
    let _one = alone();
    let s = session();
    let (was, n) = (kept(&s), steps(&s));
    assert_eq!(was, owned(("4:start;5:end2;", "2:1;5:-2", "5:line")));
    assert!(!s.data("bar_places").is_empty());
    let said = shift(&s, 8.0, 4.0, None);
    let now = owned(("6:start;7:end2;", "2:1;7:-2", "7:line"));
    assert_eq!((kept(&s), said.as_str()), (now.clone(), "2 bars added outside the editor: the repeats, keys and layout moved with the music."), "two bars put in before bar 5");
    let signs: Vec<String> = s.marks_of("repeat").iter().map(|m| format!("{} {}", str_of(&m["name"]), m["bar"])).collect();
    assert_eq!(signs, ["start 6", "end 7"], "drawn there");
    assert!(steps(&s) == n && mirror(&s).contains("6:start;7:end2;"), "no undo step made of it, the mirror kept");
    let said = shift(&s, 12.0, -4.0, None);
    assert_eq!((kept(&s), said), (was.clone(), String::new()), "the items alone back: as they were, nothing said");
    let said = shift(&s, 8.0, 4.0, None);
    assert_eq!((kept(&s), said), (now.clone(), String::new()), "again");
    s.idle(5);
    assert_eq!((kept(&s), steps(&s)), (now.clone(), n), "and nothing more after it");
    let said = shift(&s, 12.0, 0.5, None);
    assert_eq!((kept(&s), said), (now.clone(), String::new()), "a beat more: not a bar, nothing moved");
    let said = shift(&s, 12.0, 1.5, None);
    let one_more = owned(("7:start;8:end2;", "2:1;8:-2", "8:line"));
    assert!(kept(&s) == one_more && said.starts_with("1 bar added outside"), "the rest of it: one bar: {said}");
    assert_eq!((kept(&s), shift(&s, 14.0, 2.0, Some(1))), (one_more, String::new()), "one track's item moved alone: nothing moved");
    drop(s);
    let s = session();
    cut(&s, 4.0, 8.0);
    assert_eq!((kept(&s), s.notice().unwrap_or_default().as_str()), (owned(("", "2:1;4:-2", "")), "2 bars removed outside the editor: the repeats, keys and layout moved with the music."),
               "two bars taken out with the repeat on them: it's gone, the key after them stays");
    cut(&s, 8.0, 0.0);
    assert_eq!(kept(&s), was, "the items alone back: the repeat back with its bars");
    cut(&s, 4.0, 0.0);
    assert_eq!(kept(&s), was, "the last items' ends trimmed: nothing moved");
}

#[test]
fn the_editor_s_own_bar() {
    let _one = alone();
    let s = session();
    let n = steps(&s);
    s.no_bars();
    s.h.set_edit_cursor(6.5, false, false);
    s.idle(1);
    s.act("insert_bar", json!({}));
    s.idle(3);
    assert_eq!((kept(&s), s.undo()[n..].to_vec(), s.notice()), (owned(("5:start;6:end2;", "2:1;6:-2", "6:line")), vec!["insert bar".to_string()], None),
               "after bar 4: moved in its step, not a second time");
    drop(s);
    let it = |at: f64| item(at, 8.0, &[common::n(0, 4 * Q, 72)]);
    let s = Session::new(project(vec![track("Flute", vec![it(0.0), it(8.0)]), track("Oboe", vec![it(8.0)])]));
    s.idle(3);
    assert_eq!(s.data("bar_places"), "", "nothing kept by bar: where the items are isn't either");
}

// ---- what's kept by time: on the flute's track, in its first take, in the project (quarters: 4 a bar; a take's by its ticks) ----

const OF_TRACK: [(&str, &str, &str); 8] = [("clefs", "4:bass;17:alto", "4:bass;25:alto"), ("ottava_upper", "12:20:1;", "12:28:1;"), ("lyrics", "8\t\tla\n16\t-\tlu\n", "8\t\tla\n24\t-\tlu\n"),
    ("slurs", "16:0,0,0,0,1.5,0,0,0", "24:0,0,0,0,1.5,0,0,0"), ("slurs_flip", "8 20", "8 28"), ("marks_dy", "dyn:15360:p=2;", "dyn:23040:p=2;"),
    ("pins_text", "15.99895833", "23.99895833"), ("dynamics_staff", "3840;15360:2;", "3840;23040:2;")];
/// (the first item's: its second line goes on into the next)
const OF_TAKE: [(&str, &str, &str); 1] = [("ottava", "3840:7680:-1;11520:19200:1;", "3840:7680:-1;11520:26880:1;")];
const OF_PROJECT: [(&str, &str, &str); 2] = [("tempo_text", "rubato:4.000000:4.000000:1.0000;rubato:18.000000:18.000000:1.0000;", "rubato:4.000000:4.000000:1.0000;rubato:26.000000:26.000000:1.0000;"),
    ("hidden_marks", "dyn|p|15360|x\nslur||3840|x", "dyn|p|23040|x\nslur||3840|x")];

fn by_time() -> Session {
    let s = session_with(|p| p.data(OF_PROJECT[1].0, OF_PROJECT[1].1));          // (there from the start: in the layout's mirror)
    let take = s.clips(0)[0];
    for (k, v, _) in OF_TRACK { s.h.track_set(s.track(0), &format!("{EXT}{k}"), v); }
    for (k, v, _) in OF_TAKE { s.h.clip_set(take, &format!("{EXT}{k}"), v); }
    for (k, v, _) in &OF_PROJECT[..1] { s.h.project_set_bytes("ScoreEditor", k, v.as_bytes()); }
    s.idle(3);
    s
}
/// what isn't as it should be (0: as at first, 1: moved two bars on): its key, what it is, what it should be
fn off(s: &Session, moved: bool) -> Vec<(String, String, String)> {
    let want = |t: &(&str, &str, &str)| (if moved { t.2 } else { t.1 }).to_string();
    let take = s.clips(0)[0];
    OF_TRACK.iter().map(|t| (t.0, s.track_data(0, t.0), want(t)))
        .chain(OF_TAKE.iter().map(|t| (t.0, s.h.clip_get(take, &format!("{EXT}{}", t.0)).unwrap_or_default(), want(t))))
        .chain(OF_PROJECT.iter().map(|t| (t.0, s.data(t.0), want(t))))
        .filter(|x| x.1 != x.2).map(|x| (x.0.to_string(), x.1, x.2)).collect()
}
/// the tracks, takes and master with what they keep, and the items' places: as the host's undo has a state back (not
/// the project's data)
fn state(s: &Session) -> Value { serde_json::from_str(&s.h.state()).unwrap() }
fn back(s: &Session, to: &Value, items: bool) {
    let now = state(s);
    let put = |store: &Value, was: &Value, set: &dyn Fn(&str, &str)| {
        for k in store.as_object().unwrap().keys().chain(was.as_object().unwrap().keys()) { set(k, was[k].as_str().unwrap_or("")) }
    };
    let master = s.h.master_track().unwrap();
    put(&now["master"]["store"], &to["master"]["store"], &|k, v| { s.h.track_set(master, k, v); });
    for (t, tr) in list(&to["tracks"]).iter().enumerate() {
        put(&now["tracks"][t]["store"], &tr["store"], &|k, v| { s.h.track_set(s.track(t), k, v); });
        for (i, it) in list(&tr["items"]).iter().enumerate() {
            let x = s.h.items(s.track(t)).unwrap()[i];
            put(&now["tracks"][t]["items"][i]["store"], &it["store"], &|k, v| { s.h.clip_set(x.take.unwrap().0, k, v); });
            if items { s.h.item_set(x.id, "D_POSITION", num(&it["pos"])); }
        }
    }
    s.idle(3);
}

#[test]
fn what_s_kept_by_time_moves_with_the_bars() {
    let _one = alone();
    let s = by_time();
    let (was, n) = (kept(&s), steps(&s));
    let at0 = state(&s);
    assert_eq!(off(&s, false), [], "as it was");
    clear_notice(&s);
    for k in 0..2 { for i in s.h.items(s.track(k)).unwrap() { if i.pos >= 8.0 - 1e-9 { s.h.item_set(i.id, "D_POSITION", i.pos + 4.0); } } }
    let at1 = state(&s);                                           // (as the host's own step has it, before the editor's look)
    s.idle(3);
    assert_eq!(off(&s, true), [], "two bars put in: what's kept by time moved, an 8va line over them goes on");
    assert_eq!((s.notice().unwrap_or_default().as_str(), steps(&s)), ("2 bars added outside the editor: the repeats, keys, markings and layout moved with the music.", n), "said, no undo step");
    back(&s, &at0, true);
    assert!(off(&s, false).is_empty() && kept(&s) == was, "undone in the host, the tracks, takes and layout had back by it: nothing twice: {:?}", off(&s, false));
    back(&s, &at1, true);
    let now = owned(("6:start;7:end2;", "2:1;7:-2", "7:line"));
    assert!(off(&s, true).is_empty() && kept(&s) == now, "redone: {:?}", off(&s, true));
    back(&s, &at1, false);
    assert!(off(&s, true).is_empty() && kept(&s) == now, "a later step undone (the host's step before it hasn't the editor's moves): moved again: {:?}", off(&s, true));
    shift(&s, 12.0, -4.0, None);
    assert!(off(&s, false).is_empty() && kept(&s) == was, "the items alone moved back: as it was");
    let said = shift(&s, 14.0, 2.0, Some(1));
    assert!(off(&s, false).is_empty() && said.is_empty(), "one item moved alone: nothing moved");
}

#[test]
fn what_s_kept_by_time_on_bars_taken_out() {
    let _one = alone();
    let s = by_time();
    s.h.clip_set(s.clips(0)[1], &format!("{EXT}clefs_lower"), "0:bass;3840:tenor;9600:alto;");
    s.idle(2);
    cut(&s, 4.0, 8.0);
    let got: Vec<(&str, String)> = OF_TRACK.iter().map(|t| (t.0, s.track_data(0, t.0))).collect();
    let want = [("clefs", "4:bass;16:alto"), ("ottava_upper", "12:16:1;"), ("lyrics", "8\t\tla\n"), ("slurs", ""), ("slurs_flip", "8"), ("marks_dy", ""), ("pins_text", ""), ("dynamics_staff", "3840;")];
    assert_eq!(got, want.map(|w| (w.0, w.1.to_string())), "what was on them gone, the last clef there and an 8va line through them after them");
    assert_eq!((s.clip_data(0, 1, "clefs_lower"), s.clip_data(0, 0, "ottava")), ("0:bass;3840:tenor;9600:alto;7680:tenor;".into(), "3840:7680:-1;11520:15360:1;".into()),
               "in the takes: the clef cut off at the start of what's left, the line as far as the place");
    assert_eq!((s.data("tempo_text"), s.data("hidden_marks")), ("rubato:4.000000:4.000000:1.0000;".into(), "slur||3840|x".into()), "in the project");
    cut(&s, 8.0, 0.0);
    assert_eq!(off(&s, false), [], "the items alone back: all of it back");
}

#[test]
fn what_s_kept_by_time_with_the_editor_s_own_bar() {
    let _one = alone();
    let s = by_time();
    let (was, n) = (kept(&s), steps(&s));
    s.no_bars();
    s.h.set_edit_cursor(6.5, false, false);
    s.idle(1);
    let at0 = state(&s);
    s.act("insert_bar", json!({}));
    s.idle(3);
    assert_eq!((s.track_data(0, "lyrics"), s.clip_data(0, 0, "ottava"), s.data("tempo_text"), s.undo()[n..].to_vec()),
               ("8\t\tla\n20\t-\tlu\n".into(), "3840:7680:-1;11520:23040:1;".into(), "rubato:4.000000:4.000000:1.0000;rubato:22.000000:22.000000:1.0000;".into(), vec!["insert bar".to_string()]),
               "moved in its step");
    back(&s, &at0, true);
    assert!(off(&s, false).is_empty() && kept(&s) == was, "undone: {:?}", off(&s, false));
}
