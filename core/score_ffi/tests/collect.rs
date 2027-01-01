//! The readings kept between rebuilds (core/score_core/src/collect.rs: each track's reading key): through random
//! changes to everything a reading depends on (names, folders, items, notes, selections, the editor's data, a hand's
//! other hands, the tempo map), a track read again only when its key moved gives what reading it afresh gives, and so
//! does the score laid out from them.
use crate::common;
use common::*;
use std::collections::HashMap;

const NAMES: [&str; 11] = ["Flute", "Violin 1", "Snare Drum", "Contrabass", "Synth", "Guitar", "Harp", "Timpani", "Lead", "Triangle", "Viola"];
const CCS: [i32; 15] = [15, 16, 18, 19, 20, 24, 25, 64, 102, 103, 111, 11, 1, 2, 7];
const EFFECTS: [&str; 10] = ["staccato", "staccatissimo", "legato", "tenuto", "mf", "fp", "pizzicato", "none", "bogus", ""];

fn random_items(r: &mut Rng) -> Vec<Item> {
    (0..r.int(1, 2)).map(|k| {
        let mut notes: Vec<N> = vec![];
        for _ in 0..r.int(0, 16) {
            let s = r.int(0, 15) * 240;
            if notes.iter().all(|n| n.s != s) { notes.push(n(s, s + r.int(1, 4) * 120, r.int(28, 90) as i32).vel(80).chan(r.once_in(0.2) as i32)) }
        }
        let ccs: Vec<C> = (0..r.int(0, 14)).map(|_| C { chan: r.once_in(0.25) as i32, ..cc(r.int(0, 16) * 240, r.pick(&CCS), r.int(0, 127) as i32) }).collect();
        let mut it = Item { mute: r.once_in(0.1), ..item(k as f64 * 2.0, 2.0 + r.unit(), &notes).ccs(&ccs) };
        if !notes.is_empty() && r.once_in(0.4) {
            let vo: Vec<String> = (0..r.int(1, 3)).map(|_| { let n = r.pick(&notes); format!("{}:{}", n.s, n.p) }).collect();
            it = it.data("voice", &vo.join(" "));
        }
        if r.once_in(0.5) {
            let mut m: Vec<String> = (0..r.int(1, 5)).map(|_| {
                let at = if r.once_in(0.2) { format!("{}.5", r.int(0, 3000)) } else { (r.int(0, 15) * 240).to_string() };
                format!("{at}|{}|{}|{}{}", r.int(40, 80), r.pick(&EFFECTS), if r.once_in(0.3) { "a%7Cb c" } else { "txt" }, if r.once_in(0.3) { "|cls" } else { "" })
            }).collect();
            if r.once_in(0.2) { m.push("x|1|a|b".into()) }
            it = it.data("custom_marks", &(m.join(";") + ";"));
            if r.once_in(0.5) { it = it.data("mark_repeats", &format!("15:{}.000 15:{}.000 25:0.000", r.int(0, 15) * 240, r.int(0, 15) * 240)) }
        }
        it
    }).collect()
}

/// instruments, and a keyboard or two written as a folder of hands, with what the editor keeps of them; on a host
fn random_project(r: &mut Rng) -> &'static FileHost {
    let mut tracks: Vec<Tr> = (0..r.int(1, 3)).map(|_| track(r.pick(&NAMES), random_items(r))).collect();
    for _ in 0..r.int(0, 2) {
        let folder = tracks.len();
        tracks.push(track(r.pick(&["Piano", "Organ"]), vec![]));
        let hands: &[&str] = if r.once_in(0.5) { &["R.H.", "L.H."] } else { &["Upper", "Lower", "Pedal"] };
        for name in hands { tracks.push(track(name, random_items(r)).within(folder)) }
    }
    for t in &mut tracks {
        let mut put = |k: &str, v: &str| t.store.push((k.into(), v.into()));
        if r.once_in(0.4) { put("clef", r.pick(&["grand", "single", "treble", "bass", "alto", "percussion", "bogus"])) }
        if r.once_in(0.2) { put("group", "g1") }
        if r.once_in(0.3) { put("clef_upper", r.pick(&["treble", "alto", "bogus"])); put("clef_lower", r.pick(&["bass", "tenor", "x"])) }
        if r.once_in(0.3) { put("key", r.pick(&["-2", "3", "x", "1.0"])) }
        if r.once_in(0.2) { put("perc_pitch", r.pick(&["38", "x", "40.0"])) }
        if r.once_in(0.3) { put("abbr", "Fl.") }
        if r.once_in(0.4) { put("dynamics_staff", r.pick(&["480:1;960.4:2;x:1;1440:3;", "0:2;", "3.5:1;7:2", "12"])) }
        // (the profile chosen, or read in the MIDI; seen or not)
        match r.int(0, 4) { 2 => put("midi_profile", "Sample"), 3 => put("midi_profile", "None"), _ => {} }
        if r.once_in(0.2) { put("midi_profile_seen", "1") }
        for it in &mut t.items { if r.once_in(0.15) { it.store.push(("lanes".into(), "x".into())) } }
    }
    let mut p = project(tracks);
    if let Some(l) = r.pick(&[None, Some("off"), Some("push")]) { p = p.setting("link", l) }
    let h: &'static FileHost = Box::leak(Box::new(p.host()));
    score_ffi::install_any(Some(h));
    for i in 0..h.track_count().unwrap() {
        let t = h.track_at(i).unwrap();
        let write = |r: &mut Rng, op: Value| if r.once_in(0.3) { track_write(h, t, op) };
        let (at, clef, pin) = (r.int(0, 8) * 480, r.int(1, 8) * 480, r.int(0, 8) * 480);
        write(r, json!({ "op": "lyric", "tick": at, "text": hex("la"), "hyphen": at % 960 == 0, "extend": false, "verse": 1 }));
        write(r, json!({ "op": "clef_change", "which": "clefs", "tick": clef, "clef": hex("bass") }));
        write(r, json!({ "op": "clef_change", "which": "clefs_upper", "tick": clef, "clef": hex("alto") }));
        write(r, json!({ "op": "ottava", "which": "ottava", "t1": 480, "t2": 1920, "dir": 1 }));
        write(r, json!({ "op": "mark_offset", "which": "marks_dy", "key": hex("dyn|mf|480|"), "spaces": 2 }));
        write(r, json!({ "op": "mark_offset", "which": "marks_dy_upper", "key": hex("dyn|p|0|"), "spaces": -2 }));
        write(r, json!({ "op": "transposition", "semis": -2, "steps": -1 }));
        write(r, json!({ "op": "text_pin", "tick": pin, "on": true, "hands": [] }));
    }
    h
}

const KINDS: i64 = 17;
/// a random change to what a reading depends on (or to nothing it depends on): what was done
fn change(h: &FileHost, r: &mut Rng) -> String {
    let t = h.track_at(r.int(0, h.track_count().unwrap() as i64 - 1) as i32).unwrap();
    let kind = r.int(1, KINDS);
    let first = h.items(t).unwrap().into_iter().next().map(|i| (i.id, i.take.unwrap().0));
    let set = |key: &str, f: &dyn Fn(f64) -> f64| { if let Some((id, _)) = first { assert!(h.item_set(id, key, f(h.item_value(id, key).unwrap()))) } };
    let notes = |f: &mut dyn FnMut(&mut Vec<N>)| { if let Some((_, c)) = first { let mut l = notes_of(h, c); f(&mut l); set_notes(h, c, &l) } };
    let clip = |k: &str, v: String| { if let Some((_, c)) = first { h.clip_set(c, &format!("{EXT}{k}"), &v); } };
    let track = |k: &str, v: String| { h.track_set(t, &format!("{EXT}{k}"), &v); };
    let name = h.track_name(t).unwrap();
    match kind {
        1 => { h.track_name_set(t, format!("{name}x").as_bytes()); }
        2 => set("D_POSITION", &|v| v + 1.0),
        3 => set("D_LENGTH", &|v| v + 0.5),
        4 => set("B_MUTE", &|v| 1.0 - v),
        5 => set("B_LOOPSRC", &|v| 1.0 - v),
        6 => if let Some((_, c)) = first { assert!(h.clip_value_set(c, "D_STARTOFFS", h.clip_value(c, "D_STARTOFFS").unwrap() + 0.5)) },
        7 => notes(&mut |l| if let Some(n) = l.first_mut() { n.p += 1 }),
        8 => if let Some((_, c)) = first { if let Some(n) = h.note(c, 0) { h.note_select(c, 0, !n.selected); } },
        9 => notes(&mut |l| l.push(n(3840, 4080, 60).vel(80))),
        10 => clip("spell", format!("0:60:{}", r.int(0, 6))),
        11 => clip("other", r.unit().to_string()),
        12 => track("key", r.int(-3, 3).to_string()),
        13 => track("gap", r.int(1, 9).to_string()),
        14 => track("lyrics", format!("{}\tla\t\t", r.int(0, 9))),
        15 => { h.tempo_set(-1, r.int(1, 8) as f64, -1, -1.0, 60.0 + r.int(0, 60) as f64, 0, 0, false); }
        16 => if let Some(p) = h.track_parent(t) { h.track_name_set(p, if h.track_name(p).unwrap() == "Piano" { b"Pianx" } else { b"Piano" }); },
        _ => {}
    }
    format!("change {kind} on {name}")
}

fn start() {
    score_ffi::ScoreCore_Reset();
    score_ffi::ScoreCore_SetFonts(1);
    unsafe { score_ffi::ScoreCore_LanesProfiles(c"\n".as_ptr()) }
}
fn said(p: *const std::ffi::c_char) -> String { if p.is_null() { "-".into() } else { unsafe { text(p) } } }
fn cstr(s: &str) -> std::ffi::CString { std::ffi::CString::new(s).unwrap() }

/// where two texts first differ, both of them there
fn differ(a: &str, b: &str) -> Option<String> {
    let i = a.bytes().zip(b.bytes()).position(|(x, y)| x != y).or((a.len() != b.len()).then_some(a.len().min(b.len())))?;
    let there = |s: &str| String::from_utf8_lossy(&s.as_bytes()[i.saturating_sub(80)..(i + 80).min(s.len())]).into_owned();
    Some(format!("kept {} / fresh {}", there(a), there(b)))
}

/// the keyboard a track is a hand of, as its folder says: its name and its hands' indexes among the project's tracks
fn keyboard(h: &FileHost, shown: &[i64], ix: i64) -> String {
    let folder = |i: i64| h.track_parent(h.track_at(i as i32).unwrap()).filter(|&p| { let n = h.track_name(p).unwrap(); n.starts_with("Piano") || n.starts_with("Organ") });
    let Some(p) = folder(ix) else { return String::new() };
    let hands: Vec<String> = shown.iter().filter(|&&i| folder(i) == Some(p)).map(|i| i.to_string()).collect();
    if hands.len() < 2 { String::new() } else { format!("{}\n{}", h.track_name(p).unwrap(), hands.join(",")) }
}

#[test]
fn a_reading_kept_is_a_fresh_one() {
    let _one = alone();
    start();
    let (mut reads, mut kept_ones) = (0, 0);
    for seed in 1..=120 {
        let mut r = Rng::new(seed);
        let h = random_project(&mut r);
        let mut cache: HashMap<i64, (String, String)> = HashMap::new();
        for step in 1..=8 {
            let did = if step > 1 { change(h, &mut r) } else { "start".into() };
            let plan = call!(ScoreCore_Collect, "{}");
            let shown: Vec<i64> = list(&call!(ScoreCore_SourceTracks, "tracks")).iter().map(|v| v.as_i64().unwrap()).collect();
            let ints = |v: &Value| list(v).iter().map(|x| x.as_i64().unwrap()).collect::<Vec<_>>();
            assert_eq!(ints(&plan["tracks"]), shown, "seed {seed} step {step} ({did}): the tracks");
            for (i, &ix) in shown.iter().enumerate() {
                let t = h.track_at(ix as i32).unwrap();
                let read = || said(unsafe { score_ffi::ScoreCore_SourceInput(t.0, cstr(&keyboard(h, &shown, ix)).as_ptr()) });
                let key = str_of(&plan["keys"][i]);
                assert!(!key.is_empty(), "no key: {plan}");
                let fresh = read();
                assert!(fresh.starts_with("return"), "seed {seed} step {step}: not read: {fresh}");
                // (its token: the reading's own number)
                let (before, after) = fresh.split_once("token=").unwrap();
                let fresh = format!("{before}{}", after.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches(','));
                match cache.get(&ix) {
                    Some((k, was)) if *k == key => {
                        kept_ones += 1;
                        // (a table's keys come in any order)
                        if let Some(d) = differ(was, &fresh).filter(|_| lua(was) != lua(&fresh)) { panic!("seed {seed} step {step} ({did}), {}: {d}", h.track_name(t).unwrap()) }
                    }
                    _ => { cache.insert(ix, (key, fresh)); }
                }
                reads += 1;
            }
            unsafe { score_ffi::ScoreCore_Reads(c"collected".as_ptr(), std::ptr::null_mut(), 0) };
        }
    }
    println!("{reads} inputs, {kept_ones} of them kept");
    assert!(reads > 2000 && kept_ones > reads / 3 && kept_ones < reads, "{reads} inputs, {kept_ones} kept");
}

/// the score laid out: everything it answers, or why there's none
fn laid() -> String {
    let r = call!(ScoreCore_EditorFrame, r#"{"id":77,"op":"lay","log":true}"#);
    if r["laid"].is_null() || r["laid"] == false { return format!("no score: {}", call!(ScoreCore_EditorState)["message"]) }
    let places = |v: Value| cstr(&list(&v).iter().map(|i| i.to_string()).collect::<Vec<_>>().join(" "));
    let (notes, marks) = (places(call!(ScoreCore_FindNotes, "{}")), places(call!(ScoreCore_FindMarks, "{}")));
    [said(score_ffi::ScoreCore_Layout()), said(score_ffi::ScoreCore_Pages()), said(unsafe { score_ffi::ScoreCore_Hits(notes.as_ptr()) }),
     said(unsafe { score_ffi::ScoreCore_Marks(marks.as_ptr()) })].join("\n")
}

#[test]
fn a_score_from_kept_readings_is_a_fresh_one() {
    let _one = alone();
    start();
    let (mut scores, mut moved) = (0, 0);
    for seed in 1..=25 {
        let mut r = Rng::new(1000 + seed);
        let h = random_project(&mut r);
        score_ffi::ScoreCore_Reset();
        let mut last = laid();
        for step in 1..=6 {
            let mut did = change(h, &mut r);
            if step % 3 == 0 { did = format!("{did}, {}", change(h, &mut r)) }
            let kept = laid();
            score_ffi::ScoreCore_Reset();
            let fresh = laid();
            if let Some(d) = differ(&kept, &fresh) { panic!("seed {seed} step {step} ({did}): {d}") }
            scores += 1;
            if kept != last { moved += 1 }
            last = kept;
        }
    }
    println!("{scores} scores, {moved} of them moved by the change");
    assert!(moved as f64 > scores as f64 * 0.4, "{scores} scores, {moved} of them moved by the change");
}
