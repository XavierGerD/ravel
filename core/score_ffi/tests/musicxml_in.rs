//! MusicXML: a file as notation programs write them imported (Score > Import MusicXML..., the act "import_from"): its
//! tracks, notes and markings, the project's tempo map, keys and credits; packed (.mxl); one undo step; into a project
//! that has its own bars; files that aren't scores. Then that score exported and imported again: the same. (The file
//! chosen in REAPER's dialog is the app's: app.rs.)
use crate::common;
use common::*;
use score_host::Host;
use std::path::{Path, PathBuf};

const D: i32 = 4; // (divisions: a sixteenth)

/// p: "F#4", None a rest; tie: "start", "stop", both with a space
#[allow(clippy::too_many_arguments)]
fn note_full(p: Option<&str>, dur: i32, typ: &str, more: &str, notations: &str, staff: Option<i32>, voice: i32, chord: bool, tie: &str) -> String {
    let what = match p {
        Some(p) => {
            let b = p.as_bytes();
            let alter = match b[1] { b'#' => "<alter>1</alter>", b'b' => "<alter>-1</alter>", _ => "" };
            format!("<pitch><step>{}</step>{alter}<octave>{}</octave></pitch>", b[0] as char, *b.last().unwrap() as char)
        }
        None => "<rest/>".into(),
    };
    let ties: String = tie.split_whitespace().map(|t| format!("<tie type=\"{t}\"/>")).collect();
    format!("<note>{}{what}<duration>{dur}</duration>{ties}<voice>{voice}</voice><type>{typ}</type>{}{}{more}</note>",
            if chord { "<chord/>" } else { "" }, staff.map_or(String::new(), |s| format!("<staff>{s}</staff>")),
            if notations.is_empty() { String::new() } else { format!("<notations>{notations}</notations>") })
}
fn note(p: &str, dur: i32, typ: &str) -> String { note_full(Some(p), dur, typ, "", "", None, 1, false, "") }
fn rest(dur: i32) -> String { note_full(None, dur, "quarter", "", "", None, 1, false, "") }
fn marked(p: &str, dur: i32, typ: &str, notations: &str) -> String { note_full(Some(p), dur, typ, "", notations, None, 1, false, "") }
fn on(p: &str, dur: i32, typ: &str, staff: i32, voice: i32) -> String { note_full(Some(p), dur, typ, "", "", Some(staff), voice, false, "") }
fn direction(what: &str, more: &str, staff: Option<i32>) -> String {
    format!("<direction><direction-type>{what}</direction-type>{}{more}</direction>", staff.map_or(String::new(), |s| format!("<staff>{s}</staff>")))
}
fn dir(what: &str) -> String { direction(what, "", None) }
fn attributes(key: i32, clefs: &[(&str, i32)], more: &str, time: &str, divisions: i32) -> String {
    let c: String = clefs.iter().enumerate().map(|(i, (s, n))| format!("<clef number=\"{}\"><sign>{s}</sign><line>{n}</line></clef>", i + 1)).collect();
    format!("<attributes><divisions>{divisions}</divisions><key><fifths>{key}</fifths></key>{time}{}{c}{more}</attributes>",
            if clefs.len() > 1 { format!("<staves>{}</staves>", clefs.len()) } else { String::new() })
}
const THREE: &str = "<time><beats>3</beats><beat-type>4</beat-type></time>";
const FOUR: &str = "<time><beats>4</beats><beat-type>4</beat-type></time>";
const COMMON: &str = "<time symbol=\"common\"><beats>4</beats><beat-type>4</beat-type></time>";
fn backup(d: i32) -> String { format!("<backup><duration>{d}</duration></backup>") }

/// a pickup beat, then four bars of 3/4 (the third repeated twice, the last in 2/4 after a rit.)
fn flute_bars() -> Vec<String> {
    vec![
        attributes(2, &[("G", 2)], "", THREE, D) + &dir("<rehearsal>A</rehearsal>") + &dir("<words font-weight=\"bold\">Allegro</words>")
            + &direction("<metronome><beat-unit>quarter</beat-unit><per-minute>90</per-minute></metronome>", "<sound tempo=\"90\"/>", None)
            + &dir("<dynamics><p/></dynamics>")
            + &note_full(Some("F#5"), 4, "quarter", "<lyric number=\"1\"><syllabic>begin</syllabic><text>Glo</text></lyric>", "<slur type=\"start\" number=\"1\"/>", None, 1, false, ""),
        dir("<wedge type=\"crescendo\"/>")
            + &note_full(Some("G5"), 4, "quarter", "<lyric number=\"1\"><syllabic>end</syllabic><text>ri</text></lyric>", "<slur type=\"stop\" number=\"1\"/><articulations><staccato/></articulations>", None, 1, false, "")
            + &marked("A#5", 4, "quarter", "<articulations><accent/><tenuto/></articulations>") + &note_full(Some("B5"), 4, "quarter", "", "", None, 1, false, "start")
            + &dir("<wedge type=\"stop\"/>"),
        dir("<dynamics><f/></dynamics>") + &note_full(Some("B5"), 4, "quarter", "", "", None, 1, false, "stop")
            + "<note><grace slash=\"yes\"/><pitch><step>C</step><alter>1</alter><octave>6</octave></pitch><voice>1</voice><type>eighth</type></note>"
            + &marked("B5", 8, "half", "<ornaments><trill-mark/></ornaments>"),
        "<barline location=\"left\"><repeat direction=\"forward\"/></barline>".to_string() + &dir("<words>dolce</words>")
            + &dir("<words>rit.</words>") + &note("D5", 12, "half") + "<barline location=\"right\"><repeat direction=\"backward\"/></barline>",
        "<attributes><time><beats>2</beats><beat-type>4</beat-type></time></attributes>".to_string()
            + &direction("<words>a tempo</words>", "<sound tempo=\"90\"/>", None) + &dir("<dynamics><sfz/></dynamics>")
            + &marked("E5", 8, "half", "<fermata/><technical><fingering>3</fingering></technical>"),
    ]
}
fn clarinet_bars() -> Vec<String> {
    vec![
        attributes(4, &[("G", 2)], "<transpose><diatonic>-1</diatonic><chromatic>-2</chromatic></transpose>", THREE, D) + &rest(4),
        dir("<dynamics><mf/></dynamics>") + &note("E4", 12, "half"),
        note("G#4", 12, "half"),
        note("A4", 4, "quarter") + &rest(8),
        note("E4", 8, "half"),
    ]
}
fn piano_bars() -> Vec<String> {
    vec![
        attributes(2, &[("G", 2), ("F", 4)], "", THREE, D) + &on("A4", 4, "quarter", 1, 1) + &backup(4) + &note_full(None, 4, "quarter", "", "", Some(2), 5, false, ""),
        direction("<pedal type=\"start\"/>", "", Some(2)) + "<harmony><root><root-step>B</root-step></root><kind text=\"m7\">minor-seventh</kind></harmony>"
            + &on("D5", 12, "half", 1, 1) + &note_full(Some("F#5"), 12, "half", "", "", Some(1), 1, true, "")
            + &backup(12) + &on("B4", 4, "quarter", 1, 2) + "<forward><duration>8</duration></forward>"
            + &backup(12) + &on("B2", 4, "quarter", 2, 5) + &on("F#3", 4, "quarter", 2, 5) + &on("D4", 4, "quarter", 2, 5)
            + &direction("<pedal type=\"stop\"/>", "", Some(2)),
        on("D5", 12, "half", 1, 1) + &backup(12) + &on("B2", 12, "half", 2, 5),
        on("D5", 12, "half", 1, 1) + &backup(12) + &on("B2", 12, "half", 2, 5),
        on("C#5", 8, "half", 1, 1) + &backup(8) + &on("A2", 8, "half", 2, 5),
    ]
}
fn hit(step: &str, octave: i32, inst: &str, head: &str) -> String {
    format!("<note><unpitched><display-step>{step}</display-step><display-octave>{octave}</display-octave></unpitched><duration>4</duration>{}<voice>1</voice><type>quarter</type>{}</note>",
            if inst.is_empty() { String::new() } else { format!("<instrument id=\"{inst}\"/>") }, if head.is_empty() { String::new() } else { format!("<notehead>{head}</notehead>") })
}
fn drum_bars() -> Vec<String> {
    vec![attributes(0, &[("percussion", 2)], "", THREE, D) + &rest(4), hit("F", 4, "P4-I37", "") + &hit("C", 5, "", "") + &hit("G", 5, "", "x"), rest(12), rest(12), rest(8)]
}
fn document() -> String {
    let parts = [("P1", flute_bars()), ("P2", clarinet_bars()), ("P3", piano_bars()), ("P4", drum_bars())];
    let bars: String = parts.iter().map(|(k, p)| format!("<part id=\"{k}\">{}</part>",
        p.iter().enumerate().map(|(i, b)| format!("<measure number=\"{i}\"{}>{b}</measure>", if i == 0 { " implicit=\"yes\"" } else { "" })).collect::<String>())).collect();
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \"http://www.musicxml.org/dtds/partwise.dtd\">\n".to_string()
        + "<score-partwise version=\"4.0\"><work><work-title>Étude &amp; Air</work-title></work><identification><creator type=\"composer\">C. Omposer</creator></identification>"
        + "<part-list><part-group type=\"start\" number=\"1\"><group-name>Winds</group-name><group-symbol>bracket</group-symbol></part-group>"
        + "<score-part id=\"P1\"><part-name>Flute</part-name><part-abbreviation>Fl.</part-abbreviation></score-part>"
        + "<score-part id=\"P2\"><part-name>Clarinet in Bb</part-name></score-part><part-group type=\"stop\" number=\"1\"/>"
        + "<score-part id=\"P3\"><part-name>Piano</part-name></score-part>"
        + "<score-part id=\"P4\"><part-name>Drumset</part-name><score-instrument id=\"P4-I37\"><instrument-name>Kick</instrument-name></score-instrument>"
        + "<midi-instrument id=\"P4-I37\"><midi-unpitched>37</midi-unpitched></midi-instrument></score-part></part-list>" + &bars + "</score-partwise>"
}
/// a document of these parts ((id, name)...), each with its bars
fn wrap(parts: &[(&str, &str, Vec<String>)]) -> String {
    let list: String = parts.iter().map(|(i, n, _)| format!("<score-part id=\"{i}\"><part-name>{n}</part-name></score-part>")).collect();
    let bars: String = parts.iter().map(|(i, _, b)| format!("<part id=\"{i}\">{}</part>", b.iter().enumerate().map(|(k, b)| format!("<measure number=\"{}\">{b}</measure>", k + 1)).collect::<String>())).collect();
    format!("<score-partwise version=\"4.0\"><part-list>{list}</part-list>{bars}</score-partwise>")
}
/// ...the same by bars, not by parts
fn timewise(parts: &[(&str, &str, Vec<String>)]) -> String {
    let list: String = parts.iter().map(|(i, n, _)| format!("<score-part id=\"{i}\"><part-name>{n}</part-name></score-part>")).collect();
    let bars: String = (0..parts[0].2.len()).map(|k| format!("<measure number=\"{}\">{}</measure>", k + 1,
        parts.iter().map(|(i, _, b)| format!("<part id=\"{i}\">{}</part>", b[k])).collect::<String>())).collect();
    format!("<score-timewise><part-list>{list}</part-list>{bars}</score-timewise>")
}

// 4/4: a harp whose hands middle C parts, crossing nothing; a viola: a triplet, an 8va, a tremolo, a clef change,
// "cresc." with its dashes, col legno, endings, a D.C. al Fine, a cadenza; a cue note and a quarter tone left out
const TRIPLET: &str = "<time-modification><actual-notes>3</actual-notes><normal-notes>2</normal-notes></time-modification>";
fn shift(kind: &str, size: i32) -> String { format!("<octave-shift type=\"{kind}\" size=\"{size}\" number=\"1\"/>") }
fn third(step: &str, alter: bool, k: &str) -> String {
    format!("<note><pitch><step>{step}</step>{}<octave>4</octave></pitch><duration>8</duration><voice>1</voice><type>quarter</type>{TRIPLET}{}</note>",
            if alter { "<alter>-1</alter>" } else { "" }, if k.is_empty() { String::new() } else { format!("<notations><tuplet type=\"{k}\"/></notations>") })
}
fn viola_bars() -> Vec<String> {
    vec![
        attributes(-3, &[("C", 3)], "", COMMON, 12) + &third("C", false, "start") + &third("D", false, "") + &third("E", true, "stop")
            + &dir("<words>cresc.</words>") + &dir("<dashes type=\"start\" number=\"2\"/>")
            + &marked("G4", 24, "half", "<ornaments><tremolo type=\"single\">2</tremolo></ornaments>") + &dir("<dashes type=\"stop\" number=\"2\"/>"),
        "<barline location=\"left\"><ending number=\"1\" type=\"start\"/></barline>".to_string() + &dir("<dynamics><f/></dynamics>") + &dir("<words>col legno</words>")
            + &note("C5", 24, "half") + &dir(&shift("down", 8)) + &note("D5", 24, "half") + &dir(&shift("stop", 8))
            + "<barline location=\"right\"><ending number=\"1\" type=\"stop\"/><repeat direction=\"backward\"/></barline>",
        "<barline location=\"left\"><ending number=\"2\" type=\"start\"/></barline>".to_string()
            + "<attributes><key><fifths>1</fifths></key><clef><sign>G</sign><line>2</line></clef></attributes>" + &dir("<words>arco</words>")
            + &note("F#5", 24, "half") + "<note><cue/><pitch><step>A</step><octave>4</octave></pitch><duration>24</duration><voice>1</voice></note>"
            + "<note><pitch><step>B</step><alter>-0.5</alter><octave>4</octave></pitch><duration>24</duration><voice>1</voice><type>half</type></note>"
            + &direction("<words>Fine</words>", "<sound fine=\"yes\"/>", None) + "<barline location=\"right\"><ending number=\"2\" type=\"discontinue\"/></barline>",
        "<attributes><time print-object=\"no\"><beats>4</beats><beat-type>4</beat-type></time></attributes>".to_string()
            + &note("G5", 60, "quarter") + &direction("<words>D.C. al Fine</words>", "<sound dacapo=\"yes\"/>", None),
    ]
}
fn harp_bars() -> Vec<String> {
    let whole = |p: &str, staff: i32, voice: i32, notations: &str| note_full(Some(p), 4, "whole", "", notations, Some(staff), voice, false, "");
    vec![
        attributes(-3, &[("G", 2), ("F", 4)], "", COMMON, 1) + &direction("<dynamics><mp/></dynamics>", "", Some(1))
            + &whole("G4", 1, 1, "<slur type=\"start\"/><arpeggiate/>") + &backup(4) + &whole("C3", 2, 5, ""),
        "<barline location=\"left\"><ending number=\"1\" type=\"start\"/></barline>".to_string() + &whole("Ab4", 1, 1, "<slur type=\"stop\"/>") + &backup(4) + &whole("C3", 2, 5, "")
            + "<barline location=\"right\"><ending number=\"1\" type=\"stop\"/><repeat direction=\"backward\"/></barline>",
        "<barline location=\"left\"><ending number=\"2\" type=\"start\"/></barline><attributes><key><fifths>1</fifths></key></attributes>".to_string()
            + &whole("G4", 1, 1, "") + "<barline location=\"right\"><ending number=\"2\" type=\"discontinue\"/></barline>",
        on("B4", 5, "quarter", 1, 1),
    ]
}
fn second() -> Vec<(&'static str, &'static str, Vec<String>)> { vec![("P1", "Harp", harp_bars()), ("P2", "Viola", viola_bars())] }

// ---- what's read of a project ----

fn empty() -> Project { project(vec![]).setting("page", "1") }
/// a file imported into a project: the session, its toast, its card
fn imported(p: Project, file: &Path) -> (Session, Option<String>, Option<String>) {
    let s = Session::new(p);
    s.idle(3);
    s.act("import_from", json!({ "path": file.to_str().unwrap() }));
    s.idle(3);
    let st = s.st();
    let toast = st["toasts"].as_array().and_then(|t| t.last()).and_then(Value::as_str).map(String::from);
    (s, toast, st["said"]["text"].as_str().map(String::from))
}
/// a track as read: name, folder depth, notes (start, length, pitch, channel), controllers (tick, cc, value, shape),
/// what its items keep, what it keeps
#[derive(Debug, PartialEq, Clone)]
struct T { name: String, depth: i64, notes: Vec<(i64, i64, i32, i32)>, ccs: Vec<(i64, i32, i32, i32)>, take: Vec<(String, String)>, track: Vec<(String, String)> }
fn state(s: &Session) -> Value { serde_json::from_str(&s.h.state()).unwrap() }
fn store(v: &Value) -> Vec<(String, String)> {
    let mut l: Vec<(String, String)> = v.as_object().into_iter().flatten().map(|(k, v)| (k.replace("ScoreEditor.", ""), v.as_str().unwrap_or_default().to_string())).filter(|x| !x.1.is_empty()).collect();
    l.sort();
    l
}
fn tracks(s: &Session) -> Vec<T> {
    let st = state(s);
    (0..s.h.track_count().unwrap_or(0) as usize).map(|t| {
        let (mut notes, mut ccs, mut take) = (vec![], vec![], vec![]);
        for it in s.h.items(s.track(t)).unwrap() {
            let at = (it.pos * 1920.0).round() as i64;
            let clip = it.take.unwrap().0;
            notes.extend(notes_of(s.h, clip).iter().map(|n| (n.s + at, n.e - n.s, n.p, n.chan)));
            ccs.extend(s.h.ccs(clip).iter().filter(|c| c.chanmsg == 0xB0).map(|c| (c.ppq as i64 + at, c.msg2, c.msg3, c.shape)));
        }
        for it in list(&st["tracks"][t]["items"]) { take = store(&it["store"]) }
        notes.sort();
        ccs.sort();
        T { name: s.h.track_name(s.track(t)).unwrap_or_default(), depth: s.h.track_value(s.track(t), "I_FOLDERDEPTH").unwrap_or(0.0) as i64, notes, ccs, take, track: store(&st["tracks"][t]["store"]) }
    }).collect()
}
fn by_name(s: &Session, name: &str) -> T { tracks(s).into_iter().find(|t| t.name == name).unwrap_or_else(|| panic!("no {name}")) }
/// what a take's notation lanes keep (those not in its MIDI, with no profile): tick, controller, value, shape
fn lanes(t: &T) -> Vec<(i64, i32, i32, i32)> {
    let mut l: Vec<(i64, i32, i32, i32)> = kept(&t.take, "lanes").split_whitespace().skip(2).map(|e| {
        let f: Vec<i64> = e.split(':').map(|x| x.parse().unwrap()).collect();
        (f[2], f[0] as i32, f[3] as i32, f[4] as i32)
    }).collect();
    l.sort();
    l
}
fn kept<'a>(l: &'a [(String, String)], k: &str) -> &'a str { l.iter().find(|x| x.0 == k).map_or("", |x| x.1.as_str()) }
fn project_data(s: &Session) -> Vec<(String, String)> { store(&state(s)["project"]["ScoreEditor"]) }
fn pr(s: &Session, k: &str) -> String { s.data(k) }
/// the tempo map: quarter note, tempo, gradual, time signature
fn tempos(s: &Session) -> Vec<(f64, f64, bool, String)> {
    (0..s.h.tempo_count().unwrap_or(0)).filter_map(|i| s.h.tempo_marker(i)).map(|m| {
        let qn = s.h.time_qn(m.time).unwrap();
        ((qn * 100.0).round() / 100.0, (m.bpm * 10.0).round() / 10.0, m.lin, if m.num > 0 { format!("{}/{}", m.num, m.den) } else { String::new() })
    }).collect()
}
/// two projects' tracks the same, but for what a note's neighbours are said to be (the ornaments' ends), the tracks'
/// GUIDs aside
fn same(a: &Session, b: &Session) -> Result<(), String> {
    let plain = |s: &Session| -> Vec<T> {
        let st = state(s);
        let guids: Vec<String> = list(&st["tracks"]).iter().flat_map(|t| std::iter::once(str_of(&t["guid"])).chain(list(&t["items"]).iter().map(|i| str_of(&i["guid"])).collect::<Vec<_>>())).collect();
        let un = |v: &str| guids.iter().enumerate().fold(v.to_string(), |v, (i, g)| v.replace(g.as_str(), &format!("{{track {i}}}")));
        tracks(s).into_iter().map(|mut t| {
            t.take.retain(|x| !x.0.ends_with("ornament"));
            for x in t.take.iter_mut().chain(t.track.iter_mut()) { x.1 = un(&x.1) }
            t
        }).collect()
    };
    let (x, y) = (plain(a), plain(b));
    if x.len() != y.len() { return Err(format!("{} tracks, {} tracks", x.len(), y.len())) }
    let off: Vec<String> = x.iter().zip(&y).filter(|(p, q)| p != q).map(|(p, q)| format!("{p:?}\n  !=\n{q:?}")).collect();
    if off.is_empty() { Ok(()) } else { Err(off.join("\n")) }
}
/// a setting's value: a number however it's written
fn value(v: &str) -> String { v.parse::<f64>().map_or(v.to_string(), |x| format!("{x}")) }
/// exported as MusicXML, imported into an empty project: the same tracks and project data (but its tempo's beat)
fn again(s: &Session, dir: &Path, name: &str) -> (Result<(), String>, Session) {
    export(s, &dir.join(name), "musicxml");
    let file = dir.join(format!("{name}.musicxml"));
    assert!(file.is_file(), "exported: {file:?}");
    let (b, _, _) = imported(empty(), &file);
    s.front();
    let (pa, pb) = (project_data(s), project_data(&b));
    let layout = |k: &str| k.starts_with("layout_") || k == "bar_places" || k == "staff_room" || k == "hidden_line_offsets_repaired" || k == "tempo_beats";
    let mut keys: Vec<&String> = pa.iter().chain(&pb).map(|x| &x.0).filter(|k| !layout(k)).collect();
    keys.sort();
    keys.dedup();
    let get = |l: &[(String, String)], k: &str| value(kept(l, k));
    let off: Vec<String> = keys.iter().filter(|k| get(&pa, k) != get(&pb, k)).map(|k| format!("{k}: {:?} / {:?}", kept(&pa, k), kept(&pb, k))).collect();
    let r = same(s, &b).and(if off.is_empty() { Ok(()) } else { Err(off.join("; ")) });
    (r, b)
}
fn export(s: &Session, to: &Path, fmt: &str) {
    s.front();
    s.type_in(to.to_str().unwrap());
    s.tab_menu("score", "Export");
    s.act("export_go", json!({ "fmt": fmt }));
    s.win(|w| w.input = None);
    s.idle(3);
}
fn write(dir: &Path, name: &str, text: &str) -> PathBuf { let f = dir.join(name); std::fs::write(&f, text).unwrap(); f }
fn crc32(b: &[u8]) -> u32 {
    let mut c = !0u32;
    for &x in b { c ^= x as u32; for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 } } }
    !c
}
/// a zip archive of these files, stored (as a notation program packs a score: .mxl)
fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut dir) = (vec![], vec![]);
    let le16 = |v: &mut Vec<u8>, x: u16| v.extend(x.to_le_bytes());
    let le32 = |v: &mut Vec<u8>, x: u32| v.extend(x.to_le_bytes());
    for (name, data) in files {
        let (at, crc, n) = (out.len() as u32, crc32(data), data.len() as u32);
        le32(&mut out, 0x0403_4b50); for x in [20, 0, 0, 0, 0] { le16(&mut out, x) }
        for x in [crc, n, n] { le32(&mut out, x) }
        le16(&mut out, name.len() as u16); le16(&mut out, 0);
        out.extend(name.as_bytes()); out.extend(*data);
        le32(&mut dir, 0x0201_4b50); for x in [20, 20, 0, 0, 0, 0] { le16(&mut dir, x) }
        for x in [crc, n, n] { le32(&mut dir, x) }
        for x in [name.len() as u16, 0, 0, 0, 0] { le16(&mut dir, x) }
        le32(&mut dir, 0); le32(&mut dir, at);
        dir.extend(name.as_bytes());
    }
    let (at, len) = (out.len() as u32, dir.len() as u32);
    out.extend(dir);
    le32(&mut out, 0x0605_4b50); for x in [0, 0, files.len() as u16, files.len() as u16] { le16(&mut out, x) }
    le32(&mut out, len); le32(&mut out, at); le16(&mut out, 0);
    out
}
fn mxl(dir: &Path) -> PathBuf {
    let f = dir.join("Air.mxl");
    let doc = document();
    std::fs::write(&f, zipped(&[("META-INF/container.xml", b"<container><rootfiles><rootfile full-path=\"in/score.xml\"/></rootfiles></container>"), ("in/score.xml", doc.as_bytes())])).unwrap();
    f
}

#[test]
fn as_notation_programs_write_it() {
    let _one = alone();
    let dir = folder("musicxml-air");
    let (s, toast, said) = imported(empty(), &write(&dir, "Air.musicxml", &document()));
    assert_eq!((toast, said), (Some("Imported Air.musicxml: 4 instruments".into()), None), "imported: said how much");
    let names: Vec<(String, i64)> = tracks(&s).into_iter().map(|t| (t.name, t.depth)).collect();
    let is = |n: &str, d: i64| (n.to_string(), d);
    assert_eq!(names, [is("Winds", 1), is("Flute", 0), is("Clarinet in Bb", -1), is("Piano", 1), is("R.H.", 0), is("L.H.", -1), is("Drumset", 0)],
               "a track for each instrument, the bracket's in a folder, the piano's hands (over middle C) in another");

    let fl = by_name(&s, "Flute");
    let layer: Vec<String> = kept(&fl.take, "layer").split_whitespace().skip(1).map(|r| r.split(':').take(3).collect::<Vec<_>>().join(":")).collect();
    assert_eq!(layer, ["0:78:960", "960:79:960", "1920:82:960", "2880:83:1920", "4680:85:120", "4800:83:1920", "6720:74:2880", "9600:76:1920"], "the notes as written: tied ones one, a staccato one whole");
    assert_eq!(kept(&fl.take, "grace"), "4680:a", "the grace note before its own");
    assert!(fl.notes[..4] == [(0, 960, 78, 0), (960, 960, 79, 0), (1920, 960, 82, 0), (2880, 1920, 83, 0)] && fl.notes.iter().filter(|n| (4800..6720).contains(&n.0)).count() == 16,
            "played: the trill's notes, the rest as written (no MIDI profile to shorten a staccato): {:?}", fl.notes);
    assert_eq!(lanes(&fl).into_iter().filter(|c| c.1 != 11).collect::<Vec<_>>(),
               [(0, 19, 1, 0), (959, 15, 3, 0), (1919, 15, 0, 0), (1919, 19, 0, 0), (1919, 24, 1, 0), (1919, 25, 8, 0), (2879, 24, 0, 0), (2879, 25, 0, 0), (9599, 25, 8, 0), (11519, 25, 0, 0)],
               "staccato, tenuto, accent, slur and sfz on their lanes (kept with the take: no MIDI profile)");
    assert_eq!(lanes(&fl).into_iter().filter(|c| c.1 == 11).map(|c| (c.2, c.3)).collect::<Vec<_>>(), [(49, 0), (49, 1), (96, 0)], "p, a crescendo to f");
    assert_eq!((kept(&fl.take, "custom_marks"), kept(&fl.take, "ornament")), ("0.000|78||Allegro|tempo;0.000|78||A|rehearsal;6720.000|74|none|dolce;9600.000|76|sfz|sfz;9600.000|76||3|fingering", "4800:tr:2:2"),
               "rehearsal mark, tempo text, text, sfz and fingering on their notes; the ornament");
    assert_eq!((kept(&fl.track, "lyrics"), kept(&fl.track, "abbr")), ("0\t-\tGlo\n1\t\tri\n", ""), "the words sung, the short name (a usual one isn't kept)");
    assert_eq!(by_name(&s, "Clarinet in Bb").notes.iter().map(|n| n.2).collect::<Vec<_>>(), [62, 66, 67, 62], "a transposing instrument's notes as they sound");

    let (rh, lh) = (by_name(&s, "R.H."), by_name(&s, "L.H."));
    assert!(rh.notes.contains(&(960, 960, 71, 1)) && lh.notes.contains(&(2880, 960, 62, 0)), "each hand's own notes, the second voice on channel 2: {rh:?} {lh:?}");
    assert_eq!((lanes(&rh), lanes(&lh)), (vec![(959, 64, 127, 0), (3838, 64, 0, 0)], vec![(959, 64, 127, 0), (3838, 64, 0, 0)]), "the pedal for both");
    assert_eq!(kept(&rh.take, "custom_marks"), "960.000|74||Bm7|chord", "the chord symbol");
    let st = state(&s);
    assert!(st["tracks"][5]["send"].to_string().contains(&str_of(&st["tracks"][4]["guid"])), "the left hand playing through the right's track: {}", st["tracks"][5]["send"]);
    assert_eq!(by_name(&s, "Drumset").notes.iter().map(|n| n.2).collect::<Vec<_>>(), [36, 38, 42], "drums by their MIDI note, else by where they're written");

    assert_eq!(["keys", "repeats", "credit_title", "credit_composer", "written"].map(|k| pr(&s, k)), ["0:2", "3:start,end2;", "Étude & Air", "C. Omposer", "1"].map(String::from),
               "the project's keys, repeats, title and composer; shown transposed");
    let m = |q: f64, b: f64, lin: bool, sig: &str| (q, b, lin, sig.to_string());
    assert_eq!(tempos(&s), [m(0.0, 90.0, false, "1/4"), m(1.0, 90.0, false, "3/4"), m(7.0, 90.0, true, ""), m(9.98, 72.0, false, ""), m(10.0, 60.0, false, "2/4"), m(12.0, 90.0, false, "")],
               "the tempo map: a pickup bar, 3/4, the rit. to a fifth slower, a tempo with its fermata, 2/4");
    assert_eq!(s.undo(), ["import MusicXML"], "one undo step");

    let (z, toast, _) = imported(empty(), &mxl(&dir));
    assert_eq!(toast.as_deref(), Some("Imported Air.mxl: 4 instruments"));
    if let Err(e) = same(&s, &z) { panic!("packed (.mxl): the same\n{e}") }
    drop(z);

    // ---- there and back ----
    let (ok, _b) = again(&s, &dir, "Again");
    if let Err(e) = ok { panic!("exported and imported: the same tracks, notes, markings, keys, repeats and credits\n{e}") }
    let xml = std::fs::read_to_string(dir.join("Again.musicxml")).unwrap();
    assert!(xml.contains("<group-name>Winds</group-name>") && xml.matches("<score-part ").count() == 4 && xml.contains("<staves>2</staves>") && xml.contains("<sound tempo=\"72\">"),
            "the folder's name, the piano one part of two staves, the rit.'s goal");

    // (the page: Letter on its side, wider margins, small staves)
    s.front();
    s.type_in("6|0|3|Letter landscape|15");
    s.act("page_setup", json!({}));
    s.win(|w| w.input = None);
    s.idle(3);
    let (ok, b) = again(&s, &dir, "Letter");
    let page = ["staff_mm", "paper_w", "paper_h", "margin"].map(|k| value(&pr(&b, k)));
    let xml = std::fs::read_to_string(dir.join("Letter.musicxml")).unwrap();
    assert!(ok.is_ok() && page == ["6", "279.4", "215.9", "15"].map(String::from) && xml.contains("<millimeters>6</millimeters>"), "the staves' size and the paper go with it: {ok:?} {page:?}");
    drop(b);
    export(&s, &dir.join("Letter"), "svg");
    let svg: Vec<String> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "svg") && p.file_name().unwrap().to_string_lossy().starts_with("Letter")).map(|p| std::fs::read_to_string(p).unwrap()).collect();
    assert!(!svg.is_empty() && svg.iter().all(|x| x.contains("width=\"279.400mm\" height=\"215.900mm\"")), "...and the pages exported are that size: {:?}", svg.iter().map(|x| &x[..120.min(x.len())]).collect::<Vec<_>>());
}

#[test]
fn what_the_editor_doesnt_have() {
    let _one = alone();
    let dir = folder("musicxml-second");
    let (s, toast, _) = imported(empty(), &write(&dir, "second.xml", &wrap(&second())));
    assert_eq!(toast.as_deref(), Some("Imported second.xml: 2 instruments. Left out: cue notes (1), quarter tones (1)"), "what the editor doesn't have, said");
    assert_eq!(tracks(&s).iter().map(|t| t.name.clone()).collect::<Vec<_>>(), ["Harp", "Viola"], "a harp whose hands middle C parts: one track");
    let va = by_name(&s, "Viola");
    assert_eq!(va.notes[..3], [(0, 640, 60, 0), (640, 640, 62, 0), (1280, 640, 63, 0)], "a triplet of quarters");
    let lanes: Vec<&str> = kept(&va.take, "lanes").split_whitespace().filter(|e| e.starts_with("102:") || e.starts_with("18:")).collect();
    assert_eq!(lanes, ["102:0:1919:2:0", "18:0:3839:15:0", "102:0:3839:0:0", "18:0:7679:0:0"], "two strokes of tremolo, col legno to arco, on its lanes");
    assert!(kept(&va.take, "clefs") == "7680:treble;" && kept(&va.take, "ottava") == "5760:7680:1;" && !kept(&va.track, "pins_text").is_empty(), "a clef change, 8va, cresc. as text: {va:?}");
    assert_eq!(["repeats", "keys", "unmeasured", "time_symbols"].map(|k| pr(&s, k)),
               ["1:end2,ending1*1;2:fine,ending2*1;3:dc al fine;", "0:-3;2:1", "12.000000:5.000000:5/4;", "0.000000:common;"].map(String::from),
               "the endings, Fine, D.C. al Fine, a change of key, a cadenza's bar unmeasured, common time");
    let (ok, b) = again(&s, &dir, "Again2");
    if let Err(e) = ok { panic!("there and back: the same\n{e}") }
    drop(b);

    let (w, _, _) = imported(empty(), &write(&dir, "bars.xml", &timewise(&second())));
    let repeats = pr(&w, "repeats");
    if let Err(e) = same(&s, &w) { panic!("a timewise file: the same\n{e}") }
    assert_eq!(repeats, pr(&s, "repeats"));
}

#[test]
fn lines_and_pages() {
    let _one = alone();
    let dir = folder("musicxml-lines");
    let whole = |p: &str| note(p, 16, "whole");
    let bars = vec![attributes(0, &[("G", 2)], "", FOUR, D) + &dir_s(&shift("down", 15)) + &whole("C7") + &dir_s(&shift("stop", 15)),
                    whole("C5"), "<print new-system=\"yes\"/>".to_string() + &whole("C5"), whole("C5"), "<print new-page=\"yes\"/>".to_string() + &whole("C5")];
    let (s, toast, _) = imported(empty(), &write(&dir, "lines.xml", &wrap(&[("P1", "Flute", bars)])));
    assert!(pr(&s, "breaks") == "1:line 3:page" && kept(&by_name(&s, "Flute").take, "ottava") == "0:3840:2;" && !toast.clone().unwrap_or_default().contains("Left out"),
            "its lines and pages, its 15ma line: {:?} {toast:?}", pr(&s, "breaks"));
    let (ok, _b) = again(&s, &dir, "Again3");
    if let Err(e) = ok { panic!("...there and back\n{e}") }
}
fn dir_s(what: &str) -> String { dir(what) }

#[test]
fn into_a_project_with_its_own_bars() {
    let _one = alone();
    let dir = folder("musicxml-own");
    let p = project(vec![track("Oboe", vec![item(0.0, 4.0, &[n(0, 960, 72)])])]).markers(&[mk(0.0, 100.0, 4, 4)]).setting("page", "1");
    let (s, _, _) = { let s = Session::new(p.clone()); s.idle(3); (s, (), ()) };
    let was = ["keys", "credit_title", "repeats"].map(|k| pr(&s, k));
    drop(s);
    let (s, toast, said) = imported(p, &write(&dir, "Air.musicxml", &document()));
    let told = toast.or(said).unwrap_or_default();
    assert!(told.contains("Kept the project's tempo and time signatures") && tempos(&s) == [(0.0, 100.0, false, "4/4".to_string())] && ["keys", "credit_title", "repeats"].map(|k| pr(&s, k)) == was,
            "a project with items keeps its tempo, bars, keys and title; said: {told} {:?}", tempos(&s));
    let names: Vec<String> = tracks(&s).into_iter().map(|t| t.name).take(3).collect();
    assert_eq!(names, ["Oboe", "Winds", "Flute"], "the tracks after its own");
    assert!(by_name(&s, "Flute").notes[1] == (960, 960, 79, 0) && by_name(&s, "Oboe").notes.len() == 1, "their notes where the file has them");
}

#[test]
fn files_that_arent_scores() {
    let _one = alone();
    let dir = folder("musicxml-bad");
    for (name, data, why) in [("none.xml", None, "none.xml can't be imported: "), ("bad.xml", Some(&b"<score-partwise><part>"[..]), "bad.xml can't be imported: <part> isn't closed."),
                              ("other.xml", Some(b"<html></html>"), "other.xml can't be imported: it isn't a MusicXML score."),
                              ("bad.mxl", Some(b"PK\x03\x04nope"), "bad.mxl can't be imported: its archive can't be unpacked."), ("empty.xml", Some(b"<score-partwise/>"), "empty.xml can't be imported: no bars in it.")] {
        if let Some(d) = data { std::fs::write(dir.join(name), d).unwrap() }
        let (e, toast, said) = imported(empty(), &dir.join(name));
        let said = toast.or(said);
        assert!(said.clone().unwrap_or_default().starts_with(why) && tracks(&e).is_empty() && e.undo().is_empty(), "{name}: said, nothing made: {said:?}");
    }
}
