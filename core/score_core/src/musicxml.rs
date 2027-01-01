//! The score as MusicXML 4.0, as Sibelius, Dorico and MuseScore open it: what the
//! editor shows (its notes as written, their spellings, voices, beams and markings), the instruments as
//! parts, the bars with their time signatures, keys, repeats and breaks. Notes are at the pitch they
//! sound at but for a transposing part's, written with its transposition, as the format has it.
//! musicxml_in.rs reads it back.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

use crate::layout::{self, Tempo};
use crate::model::{Event, EvRef, Measure, Note, Staff};
use crate::pages::{Credits, Paper};
use crate::profiles::c_g;
use crate::repeats::{Repeats, Until};
use crate::theory::{self as t, TPQ};
use crate::time_symbols::Sym;
use crate::util::{idiv, imod};

/// the score besides its staves
pub struct Score<'a> {
    pub bars: &'a [Measure],
    /// the bars (0-based) that show no time signature
    pub unmeasured: &'a [usize],
    /// each bar's time signature drawn as C or ¢ (0-based; none past the end)
    pub syms: &'a [Option<Sym>],
    pub tempos: &'a [Tempo],
    pub repeats: &'a Repeats,
    pub credits: &'a Credits,
    /// what follows a bar (1-based): "line" or "page"
    pub breaks: &'a HashMap<usize, String>,
    /// a folder's name, by its track's GUID
    pub folder: &'a dyn Fn(&str) -> Option<String>,
    /// the tempo there (quarter notes: how many a minute): what a gradual change goes to
    pub tempo_at: &'a dyn Fn(f64) -> Option<f64>,
    pub paper: Paper,
    /// a staff's height (mm)
    pub staff_mm: f64,
}

pub(crate) const TYPES: [(i64, &str); 9] = [(8 * TPQ, "breve"), (4 * TPQ, "whole"), (2 * TPQ, "half"), (TPQ, "quarter"), (TPQ / 2, "eighth"),
    (TPQ / 4, "16th"), (TPQ / 8, "32nd"), (TPQ / 16, "64th"), (TPQ / 32, "128th")];
fn type_of(ticks: i64) -> Option<&'static str> { TYPES.iter().find(|v| v.0 == ticks).map(|v| v.1) }
pub(crate) const STEPS: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];
/// the articulations' names here and there
pub(crate) const ARTICS: [(&str, &str); 5] = [("staccato", "staccato"), ("staccatissimo", "staccatissimo"), ("tenuto", "tenuto"),
    ("accent", "accent"), ("marcato", "strong-accent")];
/// the ornaments' (an upper mordent is MusicXML's inverted one: the sign without the line)
pub(crate) const ORNAMENTS: [(&str, &str); 4] = [("tr", "trill-mark"), ("mo", "inverted-mordent"), ("ml", "mordent"), ("tu", "turn")];
pub(crate) const HEADS: [(&str, &str); 5] = [("drumX", "x"), ("drumDiamond", "diamond"), ("drumTriangle", "triangle"), ("drumCircleX", "circle-x"), ("drumPlus", "cross")];
const ACCIDENTALS: [(&str, &str); 5] = [("doubleFlat", "flat-flat"), ("flat", "flat"), ("natural", "natural"), ("sharp", "sharp"), ("doubleSharp", "double-sharp")];
const DYNAMICS: [&str; 17] = ["pppp", "ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "ffff", "sf", "sfz", "fp", "fz", "rf", "rfz", "sffz"];
/// a chord symbol's kind, as it's typed after the root
pub(crate) const KINDS: [(&str, &str); 26] = [("", "major"), ("maj7", "major-seventh"), ("Maj7", "major-seventh"), ("M7", "major-seventh"), ("m7b5", "half-diminished"),
    ("m", "minor"), ("min", "minor"), ("-", "minor"), ("7", "dominant"), ("m7", "minor-seventh"), ("min7", "minor-seventh"), ("-7", "minor-seventh"),
    ("dim", "diminished"), ("dim7", "diminished-seventh"), ("aug", "augmented"), ("+", "augmented"), ("6", "major-sixth"), ("m6", "minor-sixth"),
    ("9", "dominant-ninth"), ("maj9", "major-ninth"), ("m9", "minor-ninth"), ("11", "dominant-11th"), ("13", "dominant-13th"),
    ("sus4", "suspended-fourth"), ("sus", "suspended-fourth"), ("sus2", "suspended-second")];

fn name_in(list: &[(&'static str, &'static str)], k: &str) -> Option<&'static str> { list.iter().find(|e| e.0 == k).map(|e| e.1) }
fn esc(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect::<String>()
        .replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// a chord symbol's root, kind and bass ("Bbm7/F"): (step, alter), what's typed after it, the bass
type Chord<'a> = ((usize, i64), &'a str, Option<(usize, i64)>);
fn root(s: &str) -> Option<((usize, i64), &str)> {
    let step = STEPS.iter().position(|x| s.starts_with(x))?;
    let rest = &s[1..];
    for (sign, alter) in [("♯", 1), ("♭", -1), ("#", 1), ("b", -1)] { if let Some(r) = rest.strip_prefix(sign) { return Some(((step, alter), r)) } }
    Some(((step, 0), rest))
}
fn chord(s: &str) -> Option<Chord<'_>> {
    let (r, rest) = root(s.trim())?;
    if let Some((kind, bass)) = rest.rsplit_once('/') {
        if let Some((b, "")) = root(bass) { return Some((r, kind, Some(b))) }
    }
    Some((r, rest, None))
}

/// a part: its staves (first, how many), written with one name
struct Part { first: usize, n: usize }
/// the staves as parts: a grand staff one part, a keyboard's hands written as a folder of tracks too; each other
/// staff its own
fn parts(staves: &[Staff]) -> Vec<Part> {
    let (mut out, mut i) = (Vec::new(), 0);
    while i < staves.len() {
        let n = if staves[i].grand_part == Some(1) && staves.get(i + 1).is_some_and(|s| s.grand_part == Some(2)) { 2 } else if hands(&staves[i]) { staves[i].brace.unwrap_or(1).max(1) as usize } else { 1 };
        out.push(Part { first: i, n });
        i += n;
    }
    out
}
fn hands(st: &Staff) -> bool { st.group.as_ref().is_some_and(|g| g.starts_with("folder:")) }
fn unpitched(st: &Staff) -> bool { matches!(st.clef.as_str(), "percussion" | "drumset") }

/// something written at a place besides the notes: a staff's directions, by tick and order there
#[derive(Default)]
struct Directions(BTreeMap<(i64, u8), Vec<String>>);
/// the order at one place: what ends there, then what's there, then what starts
const ENDS: u8 = 0;
const HERE: u8 = 1;
const STARTS: u8 = 2;
impl Directions {
    /// kind: the direction-type's content; above the staff or below it; sound: what a program plays
    fn put(&mut self, tick: i64, order: u8, above: bool, kind: &str, sound: &str) {
        self.0.entry((tick, order)).or_default().push(format!(
            "<direction placement=\"{}\"><direction-type>{kind}</direction-type>@{}</direction>", if above { "above" } else { "below" },
            if sound.is_empty() { String::new() } else { format!("<sound {sound}/>") }));
    }
}

/// lines (slurs, wedges) numbered so that no two at once have the same number: each one's, by its place
fn numbered(spans: &[(i64, i64)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by_key(|&i| spans[i]);
    let (mut out, mut free) = (vec![1; spans.len()], [i64::MIN; 6]);
    for i in order {
        let k = free.iter().position(|&e| e < spans[i].0).unwrap_or(5);
        free[k] = spans[i].1;
        out[i] = k + 1;
    }
    out
}

struct Writer<'a> { staves: &'a [Staff], score: &'a Score<'a>, out: String }

/// what a staff's events have from its markings, worked out before its bars are written
#[derive(Default)]
struct Marks {
    /// inside a chord's notations (slurs, glissandos, a trill line's end), a note's fingering by its place
    notations: HashMap<EvRef, String>,
    articulations: HashMap<EvRef, String>,
    fingerings: HashMap<EvRef, Vec<(usize, String)>>,
    lyrics: HashMap<i64, String>,
    directions: Directions,
    /// chord symbols
    harmony: BTreeMap<i64, String>,
}

/// how long a chord or a rest lasts: a tuplet's, its share of its written value
fn lasts(ev: &Event) -> i64 {
    match ev.tuplet { Some(tp) if tp.num > 0 => (2 * ev.dur * tp.normal + tp.num) / (2 * tp.num), _ => ev.dur }
}
/// an event's voice: 1, 2, or a cue's (3)
fn voice_of(ev: &Event) -> usize { if ev.cue { if ev.voice == Some(4) { 4 } else { 3 } } else if ev.voice == Some(2) { 2 } else { 1 } }
/// a voice's events of a bar, in order
fn voice(events: &[Event], v: usize) -> Vec<usize> {
    let mut out: Vec<usize> = (0..events.len()).filter(|&i| voice_of(&events[i]) == v).collect();
    out.sort_by_key(|&i| events[i].t);
    out
}

impl Writer<'_> {
    fn line(&mut self, s: &str) { let _ = writeln!(self.out, "{s}"); }

    /// a staff's markings, each with the note it's of: a switch goes a tick before it
    fn marks(&self, si: usize, top: bool) -> Marks {
        let (st, mut m) = (&self.staves[si], self.marked(si, top));
        let mut starts: Vec<i64> = st.measures.iter().flat_map(|b| b.events.iter().map(|e| e.tick)).collect();
        starts.sort_unstable();
        let on = |t: i64| starts.get(starts.partition_point(|&s| s < t)).copied().filter(|s| s - t <= 2).unwrap_or(t);
        for ((t, order), list) in std::mem::take(&mut m.directions.0) { m.directions.0.entry((on(t), order)).or_default().extend(list) }
        m.harmony = std::mem::take(&mut m.harmony).into_iter().map(|(t, x)| (on(t), x)).collect();
        m
    }
    /// the markings of staff si; top: the score's first (it has the tempos and the repeats' signs)
    fn marked(&self, si: usize, top: bool) -> Marks {
        let (st, sc) = (&self.staves[si], self.score);
        let mut m = Marks::default();
        // slurs
        let spans: Vec<(i64, i64)> = st.slurs.iter().map(|s| (st.ev(s.first).tick, st.ev(s.last).tick)).collect();
        for (s, n) in st.slurs.iter().zip(numbered(&spans)) {
            if s.first == s.last { continue }
            let _ = write!(m.notations.entry(s.first).or_default(), "<slur type=\"start\" number=\"{n}\"/>");
            m.notations.entry(s.last).or_default().insert_str(0, &format!("<slur type=\"stop\" number=\"{n}\"/>"));
        }
        // glissandos to the voice's next chord, trill lines to their end
        let mut order: Vec<EvRef> = (0..st.measures.len()).flat_map(|mi| (0..st.measures[mi].events.len()).map(move |ei| EvRef { mi, ei })).filter(|&r| st.ev(r).chord).collect();
        order.sort_by_key(|&r| (voice_of(st.ev(r)), st.ev(r).tick));
        for (k, &r) in order.iter().enumerate() {
            let ev = st.ev(r);
            let same = |q: &&EvRef| voice_of(st.ev(**q)) == voice_of(ev);
            let struck = ev.notes.iter().any(|n| !n.tie_end);
            match ev.orn.as_deref() {
                Some("gl") if struck => if let Some(&q) = order[k + 1..].iter().take_while(same).find(|q| st.ev(**q).notes.iter().any(|n| !n.tie_end)) {
                    // (from the last of its tied notes: the one before that chord)
                    let from = *order[k..].iter().take_while(|p| **p != q).last().unwrap_or(&r);
                    m.notations.entry(from).or_default().push_str("<glissando type=\"start\" line-type=\"wavy\"/>");
                    m.notations.entry(q).or_default().push_str("<glissando type=\"stop\" line-type=\"wavy\"/>");
                },
                Some("tl") => {
                    let end = ev.orn_end.unwrap_or(ev.tick + lasts(ev));
                    let last = *order[k..].iter().take_while(same).take_while(|q| st.ev(**q).tick < end).last().unwrap_or(&r);
                    m.notations.entry(r).or_default().push_str("<ornaments><trill-mark/><wavy-line type=\"start\"/></ornaments>");
                    m.notations.entry(last).or_default().push_str("<ornaments><wavy-line type=\"stop\"/></ornaments>");
                }
                _ => {}
            }
        }
        // texts
        for tx in &st.texts {
            let class = tx.class.as_deref().or(tx.custom_mark.as_ref().and_then(|c| c.class.as_deref())).unwrap_or("");
            let s = esc(&tx.text);
            match class {
                "fingering" => {
                    let ev = st.ev(tx.ev);
                    let p = tx.custom_mark.as_ref().map(|c| c.pitch + st.shift);
                    let k = ev.notes.iter().position(|n| Some(n.pitch) == p).unwrap_or(ev.notes.len().saturating_sub(1));
                    m.fingerings.entry(tx.ev).or_default().push((k, s));
                }
                "breath" => m.articulations.entry(tx.ev).or_default().push_str("<breath-mark/>"),
                "caesura" => m.articulations.entry(tx.ev).or_default().push_str("<caesura/>"),
                "rehearsal" => m.directions.put(tx.tick, HERE, true, &format!("<rehearsal>{s}</rehearsal>"), ""),
                "tempo" => m.directions.put(tx.tick, HERE, true, &format!("<words font-weight=\"bold\">{s}</words>"), ""),
                "chord" if chord(&tx.text).is_some() => {
                    let ((step, alter), kind, bass) = chord(&tx.text).unwrap();
                    let mut x = format!("<harmony placement=\"above\"><root><root-step>{}</root-step>", STEPS[step]);
                    if alter != 0 { let _ = write!(x, "<root-alter>{alter}</root-alter>"); }
                    let _ = write!(x, "</root><kind text=\"{}\">{}</kind>", esc(kind), name_in(&KINDS, kind).unwrap_or("other"));
                    if let Some((step, alter)) = bass {
                        let _ = write!(x, "<bass><bass-step>{}</bass-step>", STEPS[step]);
                        if alter != 0 { let _ = write!(x, "<bass-alter>{alter}</bass-alter>"); }
                        x.push_str("</bass>");
                    }
                    m.harmony.entry(tx.tick).or_default().push_str(&(x + "@</harmony>"));
                }
                // (a stress: sfz)
                _ if tx.custom_mark.as_ref().is_some_and(|c| c.effect.as_deref() == Some("sfz")) && DYNAMICS.contains(&tx.text.as_str()) =>
                    m.directions.put(tx.tick, HERE, false, &format!("<dynamics><{}/></dynamics>", tx.text), ""),
                _ => m.directions.put(tx.tick, HERE, true, &format!("<words>{s}</words>"),
                                      match tx.text.as_str() { "pizz." => "pizzicato=\"yes\"", "arco" => "pizzicato=\"no\"", _ => "" }),
            }
        }
        // dynamics, hairpins, pedal, 8va lines
        for (dyns, pins, above) in [(Some(&st.dynamics), Some(&st.hairpins), false), (st.dynamics2.as_ref(), st.hairpins2.as_ref(), true)] {
            for d in dyns.into_iter().flatten() {
                let x = if DYNAMICS.contains(&d.text.as_str()) { format!("<{}/>", d.text) } else { format!("<other-dynamics>{}</other-dynamics>", esc(&d.text)) };
                m.directions.put(d.t, HERE, above, &format!("<dynamics>{x}</dynamics>"), "");
            }
            let pins: Vec<_> = pins.into_iter().flatten().collect();
            for (p, n) in pins.iter().zip(numbered(&pins.iter().map(|p| (p.t1, p.t2 - 1)).collect::<Vec<_>>())) {
                let n = n + if above { 3 } else { 0 };
                if st.pin_text.contains(&p.t1) {
                    let s = if p.dir > 0 { "cresc." } else { "decresc." };
                    m.directions.put(p.t1, STARTS, above, &format!("<words font-style=\"italic\">{s}</words></direction-type><direction-type><dashes type=\"start\" number=\"{n}\"/>"), "");
                    m.directions.put(p.t2, ENDS, above, &format!("<dashes type=\"stop\" number=\"{n}\"/>"), "");
                } else {
                    let kind = if p.dir > 0 { "crescendo" } else { "diminuendo" };
                    m.directions.put(p.t1, STARTS, above, &format!("<wedge type=\"{kind}\" number=\"{n}\"/>"), "");
                    m.directions.put(p.t2, ENDS, above, &format!("<wedge type=\"stop\" number=\"{n}\"/>"), "");
                }
            }
        }
        let end = sc.bars.last().map_or(0, |b| b.start + b.len);
        for p in &st.pedals {
            m.directions.put(p.t1, STARTS, false, "<pedal type=\"start\" line=\"yes\"/>", "damper-pedal=\"yes\"");
            m.directions.put(p.t2.unwrap_or(end).min(end), ENDS, false, "<pedal type=\"stop\" line=\"yes\"/>", "damper-pedal=\"no\"");
        }
        for o in &st.ottavas {
            m.directions.put(o.t1, STARTS, o.dir > 0, &format!("<octave-shift type=\"{}\" size=\"{}\"/>", if o.dir > 0 { "down" } else { "up" }, 7 * o.dir.abs() + 1), "");
            m.directions.put(o.t2.min(end), ENDS, o.dir > 0, &format!("<octave-shift type=\"stop\" size=\"{}\"/>", 7 * o.dir.abs() + 1), "");
        }
        // lyrics: a syllable starts, goes on in or ends a word by the hyphens before and after it
        let mut open: HashMap<i64, bool> = HashMap::new();
        let mut lyrics: Vec<_> = st.lyrics.iter().collect();
        lyrics.sort_by_key(|l| l.tick);
        for l in lyrics {
            let was = open.insert(l.verse.max(1), l.hyphen).unwrap_or(false);
            let how = match (was, l.hyphen) { (false, false) => "single", (false, true) => "begin", (true, true) => "middle", (true, false) => "end" };
            let _ = write!(m.lyrics.entry(l.tick).or_default(), "<lyric number=\"{}\"><syllabic>{how}</syllabic><text>{}</text>{}</lyric>", l.verse.max(1), esc(&l.text),
                           if l.extend { "<extend/>" } else { "" });
        }
        if !top { return m }
        // tempos
        for tp in sc.tempos {
            let (tick, kind) = (tp.tick as i64, tp.kind.as_deref().unwrap_or("metro"));
            if kind == "metro" {
                let bar = sc.bars.iter().find(|b| b.start <= tick && tick < b.start + b.len);
                let beat = tp.beat.unwrap_or(if bar.is_some_and(|b| crate::model::compound(b.num, b.den)) { 1.5 } else { 1.0 });
                let qpm = tp.qpm.unwrap_or(120.0);
                let dotted = [0.75, 1.5, 3.0].iter().any(|b| (beat - b).abs() < 1e-6);
                let unit = type_of(((if dotted { beat / 1.5 } else { beat }) * TPQ as f64).round() as i64).unwrap_or("quarter");
                let x = format!("<metronome><beat-unit>{unit}</beat-unit>{}<per-minute>{}</per-minute></metronome>", if dotted { "<beat-unit-dot/>" } else { "" }, round2(qpm / beat));
                m.directions.put(tick, HERE, true, &x, &format!("tempo=\"{}\"", round2(qpm)));
            } else if let Some((_, s)) = layout::TEMPO_TEXT.iter().find(|p| p.0 == kind) {
                if tp.cont == Some(true) { continue }
                let sound = match (kind, tp.qpm) { ("atempo", Some(q)) => format!("tempo=\"{}\"", round2(q)), _ => String::new() };
                m.directions.put(tick, HERE, true, &format!("<words font-style=\"italic\">{s}</words>"), &sound);
                if let (true, Some(t2), Some(q)) = (matches!(kind, "rit" | "accel"), tp.t2, tp.q2.and_then(sc.tempo_at)) {
                    m.directions.0.entry((t2 as i64, ENDS)).or_default().push(format!("<sound tempo=\"{}\">@</sound>", round2(q)));
                }
            }
        }
        // the repeats' signs
        for (&i, s) in sc.repeats {
            let Some(b) = sc.bars.get(i) else { continue };
            let end = b.start + b.len;
            if s.segno { m.directions.put(b.start, HERE, true, "<segno/>", "segno=\"segno\""); }
            if s.coda { m.directions.put(b.start, HERE, true, "<coda/>", "coda=\"coda\""); }
            if s.to_coda { m.directions.put(end, ENDS, true, "<words>To Coda</words>", "tocoda=\"coda\""); }
            if s.fine { m.directions.put(end, ENDS, true, "<words>Fine</words>", "fine=\"yes\""); }
            if let Some((segno, until)) = s.jump {
                let words = format!("{}{}", if segno { "D.S." } else { "D.C." }, match until { Until::End => "", Until::Fine => " al Fine", Until::Coda => " al Coda" });
                m.directions.put(end, ENDS, true, &format!("<words>{words}</words>"), if segno { "dalsegno=\"segno\"" } else { "dacapo=\"yes\"" });
            }
        }
        m
    }

    fn clef(st: &Staff, name: &str) -> String {
        let (sign, line) = match name { "treble" => ("G", 2), "bass" => ("F", 4), "alto" => ("C", 3), "tenor" => ("C", 4), _ => ("percussion", 2) };
        if sign == "percussion" { return "<sign>percussion</sign>".into() }
        let oct = match st.octave_mark.as_deref() { Some("8vb") => "<clef-octave-change>-1</clef-octave-change>", Some("8va") => "<clef-octave-change>1</clef-octave-change>", _ => "" };
        format!("<sign>{sign}</sign><line>{line}</line>{oct}")
    }
    /// how far down the staff's notes are from what it says they're written at to what the format wants: an
    /// octave clef's notes are at the pitch they sound at
    fn down(st: &Staff) -> i64 { match st.octave_mark.as_deref() { Some("8vb") => 1, Some("8va") => -1, _ => 0 } }
    /// a transposing part's, or one that sounds an octave away
    fn transpose(st: &Staff) -> Option<String> {
        let total = st.shift - 12 * Self::down(st);
        if total == 0 || unpitched(st) { return None }
        // (whole octaves apart from the rest; an E flat clarinet's third goes up, no octave down from it)
        let semis = st.trans.as_ref().map_or(0, |tr| tr.semis % 12);
        let steps = st.trans.as_ref().map_or(0, |tr| imod(tr.steps, 7) - if semis < 0 { 7 } else { 0 });
        let oct = idiv(total - semis, 12);
        Some(format!("<transpose><diatonic>{}</diatonic><chromatic>{}</chromatic>{}</transpose>", -steps, -semis,
                     if oct != 0 { format!("<octave-change>{}</octave-change>", -oct) } else { String::new() }))
    }
    /// a pitch as written on the staff
    fn pitch(st: &Staff, pitch: i64, step: i64, alter: i64, octave: i64) -> String {
        let oct = t::spell_as(pitch, step).map_or(octave, |v| v.1) - Self::down(st);
        format!("<pitch><step>{}</step>{}<octave>{oct}</octave></pitch>", STEPS[step as usize], if alter != 0 { format!("<alter>{alter}</alter>") } else { String::new() })
    }

    /// a chord or a rest: its notes. dur: how long (divisions); part: its number, own: the staff's place in it;
    /// v: its voice's number; beams: its beam elements
    #[allow(clippy::too_many_arguments)]
    fn event(&mut self, st: &Staff, r: EvRef, dur: i64, part: &Part, pi: usize, v: usize, own: usize, beams: &str, marks: &Marks, fermata: bool) {
        let ev = st.ev(r);
        let staff = match ev.cross { Some(c) if part.n > 1 && (0..part.n as i64).contains(&(own as i64 + c)) => own as i64 + c, _ => own as i64 } + 1;
        let staff = if part.n > 1 { format!("<staff>{staff}</staff>") } else { String::new() };
        // (how it's written: its value, its dots, its tuplet or two-note tremolo)
        let mut value = String::new();
        let size = if ev.cue { " size=\"cue\"" } else { "" };
        if let Some(ty) = type_of(ev.written_base()) { let _ = write!(value, "<type{size}>{ty}</type>"); }
        let cue = if ev.cue { "<cue/>" } else { "" };
        for _ in 0..ev.dots { value.push_str("<dot/>") }
        let mut time = String::new();
        if let Some(tp) = ev.tuplet {
            let normal = type_of(idiv(tp.e - tp.s, tp.normal.max(1))).map_or(String::new(), |ty| format!("<normal-type>{ty}</normal-type>"));
            time = format!("<time-modification><actual-notes>{}</actual-notes><normal-notes>{}</normal-notes>{normal}</time-modification>", tp.num, tp.normal);
        } else if ev.fingered > 0 {
            time = "<time-modification><actual-notes>2</actual-notes><normal-notes>1</normal-notes></time-modification>".into();
        }
        let mut notations = marks.notations.get(&r).cloned().unwrap_or_default();
        if let Some(tp) = ev.tuplet {
            if ev.t <= tp.s { notations.push_str("<tuplet type=\"start\"/>") }
            if ev.t + lasts(ev) >= tp.e - 2 { notations.push_str("<tuplet type=\"stop\"/>") }
        }
        if fermata { notations.push_str("<fermata/>") }
        if !ev.chord {
            let rest = if ev.whole_rest { "<rest measure=\"yes\"/>" } else { "<rest/>" };
            let hidden = if ev.hidden { " print-object=\"no\"" } else { "" };
            if ev.whole_rest { value.clear() }
            let notations = if notations.is_empty() { notations } else { format!("<notations>{notations}</notations>") };
            self.line(&format!("<note{hidden}>{cue}{rest}<duration>{dur}</duration><voice>{v}</voice>{value}{time}{staff}{notations}</note>"));
            return
        }
        for g in ev.graces.iter().flatten() {
            let slash = if g.grace.as_ref().and_then(|v| v.as_str()) == Some("p") { "" } else { " slash=\"yes\"" };
            let acc = g.acc.and_then(|a| name_in(&ACCIDENTALS, a)).map_or(String::new(), |a| format!("<accidental>{a}</accidental>"));
            let ty = if ev.graces.as_ref().is_some_and(|l| l.len() > 1) { "16th" } else { "eighth" };
            let p = Self::pitch(st, g.pitch, g.step, g.alter, g.octave);
            self.line(&format!("<note><grace{slash}/>{p}<voice>{v}</voice><type>{ty}</type>{acc}{staff}</note>"));
        }
        let mut ornaments = String::new();
        if let Some(o) = ev.orn.as_deref().and_then(|o| name_in(&ORNAMENTS, o)) { let _ = write!(ornaments, "<{o}/>"); }
        if let Some(n) = ev.tremolo.filter(|&n| n > 0) {
            let kind = match ev.fingered { 1 => "start", 2 => "stop", _ => "single" };
            let _ = write!(ornaments, "<tremolo type=\"{kind}\">{}</tremolo>", if n > 3 { n - 3 } else { n });
        }
        if !ornaments.is_empty() { let _ = write!(notations, "<ornaments>{ornaments}</ornaments>"); }
        let mut artics: String = ev.artic.iter().flatten().filter_map(|a| name_in(&ARTICS, a)).map(|a| format!("<{a}/>")).collect();
        artics.push_str(marks.articulations.get(&r).map_or("", String::as_str));
        if !artics.is_empty() { let _ = write!(notations, "<articulations>{artics}</articulations>"); }
        let struck = |n: &Note| !n.tie_end;
        for (k, n) in ev.notes.iter().enumerate() {
            let p = if unpitched(st) {
                // (as on a treble staff: where it's drawn)
                let dn = if st.clef == "drumset" { t::clef("treble").bottom + n.pos } else { 7 * 4 + 6 };
                format!("<unpitched><display-step>{}</display-step><display-octave>{}</display-octave></unpitched>", STEPS[imod(dn, 7) as usize], idiv(dn, 7))
            } else { Self::pitch(st, n.pitch, n.step, n.alter, n.octave) };
            let tie = |on: bool, how: &str, what: &str| if on { format!("<{what} type=\"{how}\"/>") } else { String::new() };
            let ties = if ev.cue { String::new() } else { tie(n.tie_end, "stop", "tie") + &tie(n.tie_start, "start", "tie") };
            let mut own = tie(n.tie_end, "stop", "tied") + &tie(n.tie_start, "start", "tied");
            if k == 0 { own.push_str(&notations) }
            if ev.orn.as_deref() == Some("ar") && struck(n) { own.push_str("<arpeggiate/>") }
            let fingers: String = marks.fingerings.get(&r).into_iter().flatten().filter(|f| f.0 == k).map(|f| format!("<fingering>{}</fingering>", f.1)).collect();
            let sign = match n.sign { Some("brassMuteOpen") => "<open/>", Some("brassMuteHalfClosed") => "<half-muted/>", Some("brassMuteClosed") => "<stopped/>", _ => "" };
            if !fingers.is_empty() || !sign.is_empty() { let _ = write!(own, "<technical>{fingers}{sign}</technical>"); }
            let own = if own.is_empty() { own } else { format!("<notations>{own}</notations>") };
            let instrument = if unpitched(st) { format!("<instrument id=\"P{pi}-I{}\"/>", n.pitch - st.shift) } else { String::new() };
            let acc = n.acc.and_then(|a| name_in(&ACCIDENTALS, a)).map_or(String::new(), |a| format!("<accidental{}>{a}</accidental>", if n.courtesy { " cautionary=\"yes\"" } else { "" }));
            let stem = ev.stem.filter(|_| ev.written_base() < 4 * TPQ).map_or(String::new(), |s| format!("<stem>{s}</stem>"));
            let head = n.head.and_then(|h| name_in(&HEADS, h)).or(n.ghost.then_some("normal"))
                .map_or(String::new(), |h| format!("<notehead{}>{h}</notehead>", if n.ghost { " parentheses=\"yes\"" } else { "" }));
            let (chord, beams) = if k > 0 { ("<chord/>", "") } else { ("", beams) };
            let lyric = if k == 0 && struck(n) && voice_of(ev) == 1 { marks.lyrics.get(&ev.tick).map_or("", String::as_str) } else { "" };
            self.line(&format!("<note>{cue}{chord}{p}<duration>{dur}</duration>{ties}{instrument}<voice>{v}</voice>{value}{acc}{time}{stem}{head}{staff}{beams}{own}{lyric}</note>"));
        }
    }

    /// a bar of a staff in one voice: its notes, and with them (directions: the first voice's) what's written
    /// at their places. What's between two notes is written before the later one's, so far off it
    #[allow(clippy::too_many_arguments)]
    fn voice(&mut self, si: usize, mi: usize, own: usize, v: usize, part: &Part, pi: usize, marks: &Marks) {
        let (st, bar) = (&self.staves[si], &self.score.bars[mi]);
        let events = &st.measures[mi].events;
        let order = voice(events, v);
        let number = own * 4 + v;
        let v2 = v > 1;
        let staff = if part.n > 1 { format!("<staff>{}</staff>", own + 1) } else { String::new() };
        let end = bar.start + bar.len;
        // (what's here: from this bar's start on, what ends at its end; what starts there is the next one's)
        let mut here: Vec<(i64, String)> = Vec::new();
        if !v2 {
            for (&tick, x) in marks.harmony.range(bar.start..end) { here.push((tick, x.clone())) }
            for (&(tick, order), list) in &marks.directions.0 {
                if tick < bar.start || tick > end || tick == end && order != ENDS || tick == bar.start && order == ENDS && mi > 0 { continue }
                here.extend(list.iter().map(|x| (tick, x.clone())));
            }
            here.sort_by_key(|h| h.0);
        }
        let mut here = here.into_iter().peekable();
        let mut clefs = st.measures[mi].clefs.iter().filter(|c| c.0 > 0 && !v2).peekable();
        let mut at = 0;
        for (k, &ei) in order.iter().enumerate() {
            let ev = &events[ei];
            if ev.t > at { self.line(&format!("<forward><duration>{}</duration><voice>{number}</voice>{staff}</forward>", ev.t - at)); at = ev.t }
            while let Some(c) = clefs.next_if(|c| c.0 <= at) {
                let n = if part.n > 1 { format!(" number=\"{}\"", own + 1) } else { String::new() };
                self.line(&format!("<attributes><clef{n}>{}</clef></attributes>", Self::clef(st, &c.2)));
            }
            let next = order.get(k + 1).map_or(bar.len, |&e| events[e].t);
            let long = lasts(ev);
            let dur = if (next - ev.t - long).abs() <= 2 || ev.whole_rest { next - ev.t } else { long };
            while let Some((tick, x)) = here.next_if(|h| h.0 - bar.start < at + dur.max(1)) { self.direction(&x, tick - bar.start - at, number, &staff) }
            let level = |i: Option<&usize>| i.map(|&i| &events[i]).filter(|e| e.chord && e.beam_group.is_some() && e.beam_group == ev.beam_group).map_or(0, |e| e.beams.unwrap_or(0));
            let (mut prev, mut next_beams) = (level(k.checked_sub(1).and_then(|k| order.get(k))), level(order.get(k + 1)));
            // (a beam across the barline: from the bar before's last chord, to the next bar's first)
            let across = |bar: Option<usize>, g: Option<i64>, last: bool| -> i64 {
                let Some(evs) = bar.and_then(|b| st.measures.get(b)).map(|b| &b.events) else { return 0 };
                let o = voice(evs, v);
                o.get(if last { o.len().wrapping_sub(1) } else { 0 }).map(|&i| &evs[i])
                    .filter(|e| e.chord && e.beam_group.is_some() && e.beam_group == g).map_or(0, |e| e.beams.unwrap_or(0))
            };
            if ev.chord && k == 0 && ev.beam_prev.is_some() { prev = across(mi.checked_sub(1), ev.beam_prev, true) }
            if ev.chord && k + 1 == order.len() && ev.beam_next.is_some() { next_beams = across(Some(mi + 1), ev.beam_next, false) }
            let mut beams = String::new();
            if prev + next_beams > 0 {
                for l in 1..=ev.beams.unwrap_or(0) {
                    let how = match (prev >= l, next_beams >= l) { (true, true) => "continue", (false, true) => "begin", (true, false) => "end", _ => if prev > 0 { "backward hook" } else { "forward hook" } };
                    let _ = write!(beams, "<beam number=\"{l}\">{how}</beam>");
                }
            }
            let fermata = !ev.whole_rest && self.score.tempos.iter().any(|tp| tp.kind.as_deref() == Some("fermata") && tp.tick == ev.tick as f64);
            let (st, r) = (&self.staves[si], EvRef { mi, ei });
            self.event(st, r, dur, part, pi, number, own, &beams, marks, fermata);
            at += dur;
        }
        for (tick, x) in here { self.direction(&x, tick - bar.start - at, number, &staff) }
        if at < bar.len { self.line(&format!("<forward><duration>{}</duration></forward>", bar.len - at)) }
    }
    /// a direction (or a chord symbol) `off` after the place reached
    fn direction(&mut self, x: &str, off: i64, voice: usize, staff: &str) {
        let offset = if off != 0 { format!("<offset>{off}</offset>") } else { String::new() };
        let voice = if x.starts_with("<direction") { format!("<voice>{voice}</voice>") } else { String::new() };
        let staff = if x.starts_with("<sound") { "" } else { staff };
        // (its place: the last "@", what's typed in a text may have others)
        if let Some(i) = x.rfind('@') { self.line(&format!("{}{offset}{voice}{staff}{}", &x[..i], &x[i + 1..])) }
    }

    fn part(&mut self, part: &Part, pi: usize) {
        let (first, last) = (part.first, part.first + part.n - 1);
        let staves = self.staves;
        let marks: Vec<Marks> = (first..=last).map(|si| self.marks(si, si == 0)).collect();
        self.line(&format!("<part id=\"P{pi}\">"));
        let (mut key, mut time) = (None, None);
        for (mi, bar) in self.score.bars.iter().enumerate() {
            let sc = self.score;
            self.line(&format!("<measure number=\"{}\">", mi + 1));
            match if mi > 0 { sc.breaks.get(&mi).map(String::as_str) } else { None } {
                Some("line") => self.line("<print new-system=\"yes\"/>"),
                Some("page") => self.line("<print new-page=\"yes\"/>"),
                _ => {}
            }
            // the bar's start: its key, its time signature, its clefs where they change
            let mut attr = String::new();
            if mi == 0 { let _ = write!(attr, "<divisions>{TPQ}</divisions>"); }
            let fifths = staves[first].measures[mi].key;
            if key != Some(fifths) {
                let mode = if key.is_none() && staves[first].minor == Some(true) { "minor" } else { "major" };
                let _ = write!(attr, "<key><fifths>{fifths}</fifths><mode>{mode}</mode></key>");
                key = Some(fifths);
            }
            let free = sc.unmeasured.contains(&mi);
            let sym = sc.syms.get(mi).copied().flatten().filter(|_| !free);
            if time != Some((bar.num, bar.den, free, sym)) {
                let how = if free { " print-object=\"no\"".to_string() } else { sym.map_or(String::new(), |s| format!(" symbol=\"{}\"", s.name())) };
                let _ = write!(attr, "<time{how}><beats>{}</beats><beat-type>{}</beat-type></time>", bar.num, bar.den);
                time = Some((bar.num, bar.den, free, sym));
            }
            if mi == 0 && part.n > 1 { let _ = write!(attr, "<staves>{}</staves>", part.n); }
            for (own, si) in (first..=last).enumerate() {
                let (st, b) = (&staves[si], &staves[si].measures[mi]);
                // (the clef the bar starts with: as the bar before's ended, or another)
                let ended = |m: usize| { let b = &st.measures[m]; b.clefs.last().map_or(b.clef.as_str(), |c| c.2.as_str()) };
                let starts = b.clefs.iter().find(|c| c.0 <= 0).map_or(b.clef.as_str(), |c| c.2.as_str());
                if mi > 0 && ended(mi - 1) == starts { continue }
                let _ = write!(attr, "<clef{}>{}</clef>", if part.n > 1 { format!(" number=\"{}\"", own + 1) } else { String::new() }, Self::clef(st, starts));
            }
            if mi == 0 {
                if staves[first].clef == "percussion" { attr.push_str("<staff-details><staff-lines>1</staff-lines></staff-details>") }
                if let Some(tr) = Self::transpose(&staves[first]) { attr.push_str(&tr) }
            }
            if !attr.is_empty() { self.line(&format!("<attributes>{attr}</attributes>")) }
            // the repeats: a barline before the bar, one after it
            let signs = sc.repeats.get(&mi);
            let ending = crate::repeats::ending_at(sc.repeats, mi);
            let passes = |e: &crate::repeats::Ending| e.passes.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
            let starts = ending.filter(|e| e.0 == mi).map_or(String::new(), |(_, e)| format!("<ending number=\"{0}\" type=\"start\">{0}.</ending>", passes(e)));
            let begins = signs.is_some_and(|s| s.start);
            if begins || !starts.is_empty() {
                self.line(&format!("<barline location=\"left\">{}{starts}{}</barline>", if begins { "<bar-style>heavy-light</bar-style>" } else { "" }, if begins { "<repeat direction=\"forward\"/>" } else { "" }));
            }
            for (own, si) in (first..=last).enumerate() {
                for v in 1..=4 {
                    if v > 1 && !staves[si].measures[mi].events.iter().any(|e| voice_of(e) == v) { continue }
                    if own > 0 || v > 1 { self.line(&format!("<backup><duration>{}</duration></backup>", bar.len)) }
                    self.voice(si, mi, own, v, part, pi, &marks[own]);
                }
            }
            let times = signs.map_or(0, |s| s.end);
            let last_bar = mi + 1 == sc.bars.len();
            let ends = ending.filter(|(b, e)| b + e.bars == mi + 1)
                .map_or(String::new(), |(_, e)| format!("<ending number=\"{}\" type=\"{}\"/>", passes(e), if times > 0 { "stop" } else { "discontinue" }));
            if times > 0 || !ends.is_empty() || last_bar {
                let style = if times > 0 || last_bar { "<bar-style>light-heavy</bar-style>" } else { "" };
                let times = match times { 0 => String::new(), 2 => "<repeat direction=\"backward\"/>".into(), n => format!("<repeat direction=\"backward\" times=\"{n}\"/>") };
                self.line(&format!("<barline location=\"right\">{style}{ends}{times}</barline>"));
            }
            self.line("</measure>");
        }
        self.line("</part>");
    }

    /// the parts' names, in the brackets and braces the score has them in
    fn part_list(&mut self, parts: &[Part]) {
        self.line("<part-list>");
        let staves = self.staves;
        let sections = layout::sections(staves);
        // (a brace over separate parts: instruments grouped by hand)
        let braces: Vec<(usize, usize)> = (0..staves.len()).filter(|&i| staves[i].grand_part.is_none() && !hands(&staves[i]))
            .filter_map(|i| staves[i].brace.filter(|&n| n > 1).map(|n| (i, i + n as usize - 1))).collect();
        let groups: Vec<(usize, usize, &str)> = sections.iter().map(|s| (s.0, s.1, "bracket")).chain(braces.iter().map(|b| (b.0, b.1, "brace"))).collect();
        for (k, p) in parts.iter().enumerate() {
            for (n, g) in groups.iter().enumerate().filter(|g| g.1.0 == p.first) {
                let name = staves[g.0].folder.as_deref().filter(|_| g.2 == "bracket").and_then(self.score.folder).filter(|n| !n.is_empty())
                    .map_or(String::new(), |n| format!("<group-name>{}</group-name>", esc(&n)));
                self.line(&format!("<part-group type=\"start\" number=\"{}\">{name}<group-symbol>{}</group-symbol><group-barline>yes</group-barline></part-group>", n + 1, g.2));
            }
            let st = &staves[p.first];
            let id = k + 1;
            let mut x = format!("<score-part id=\"P{id}\"><part-name>{}</part-name>", esc(&st.name));
            let short = st.short_name();
            if !short.is_empty() { let _ = write!(x, "<part-abbreviation>{}</part-abbreviation>", esc(&short)); }
            if unpitched(st) {
                // (each of its notes an instrument of its own, played on the drums' channel)
                let mut keys: Vec<i64> = st.measures.iter().flat_map(|b| &b.events).flat_map(|e| &e.notes).map(|n| n.pitch - st.shift).collect::<HashSet<_>>().into_iter().collect();
                keys.sort_unstable();
                for p in &keys { let _ = write!(x, "<score-instrument id=\"P{id}-I{p}\"><instrument-name>{}</instrument-name></score-instrument>", esc(&if st.clef == "drumset" { st.drums.name(*p) } else { format!("{} {p}", st.name) })); }
                for p in &keys { let _ = write!(x, "<midi-instrument id=\"P{id}-I{p}\"><midi-channel>10</midi-channel><midi-unpitched>{}</midi-unpitched></midi-instrument>", p + 1); }
            }
            self.line(&(x + "</score-part>"));
            for (n, _) in groups.iter().enumerate().rev().filter(|g| g.1.1 == p.first + p.n - 1) {
                self.line(&format!("<part-group type=\"stop\" number=\"{}\"/>", n + 1));
            }
        }
        self.line("</part-list>");
    }
}

/// two decimals at most
fn round2(v: f64) -> String { let s = format!("{v:.2}"); s.trim_end_matches('0').trim_end_matches('.').to_string() }

/// the staves as a MusicXML document
pub fn write(staves: &[Staff], score: &Score) -> String {
    let mut w = Writer { staves, score, out: String::new() };
    w.line("<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    w.line("<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \"http://www.musicxml.org/dtds/partwise.dtd\">");
    w.line("<score-partwise version=\"4.0\">");
    let c = score.credits;
    if let Some(s) = &c.title { w.line(&format!("<work><work-title>{}</work-title></work>", esc(s))) }
    if let Some(s) = &c.subtitle { w.line(&format!("<movement-title>{}</movement-title>", esc(s))) }
    let by = |s: &Option<String>, kind: &str| s.as_ref().map_or(String::new(), |s| format!("<creator type=\"{kind}\">{}</creator>", esc(s)));
    w.line(&format!("<identification>{}{}<encoding><software>Ravel</software><supports element=\"accidental\" type=\"yes\"/><supports element=\"beam\" type=\"yes\"/>\
                     <supports element=\"print\" attribute=\"new-system\" type=\"yes\" value=\"yes\"/><supports element=\"stem\" type=\"yes\"/></encoding></identification>",
                    by(&c.composer, "composer"), by(&c.lyricist, "lyricist")));
    // (a tenth: a fortieth of a staff's height)
    let t = |mm: f64| c_g(mm * 40.0 / score.staff_mm, 8);
    let (p, m) = (&score.paper, t(score.paper.margin));
    w.line(&format!("<defaults><scaling><millimeters>{}</millimeters><tenths>40</tenths></scaling><page-layout><page-height>{}</page-height><page-width>{}</page-width>\
                     <page-margins type=\"both\"><left-margin>{m}</left-margin><right-margin>{m}</right-margin><top-margin>{m}</top-margin><bottom-margin>{m}</bottom-margin></page-margins></page-layout></defaults>",
                    c_g(score.staff_mm, 6), t(p.h), t(p.w)));
    let list = parts(staves);
    w.part_list(&list);
    for (k, p) in list.iter().enumerate() { w.part(p, k + 1) }
    w.line("</score-partwise>");
    w.out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chord_symbols_taken_apart() {
        assert_eq!(chord("Bbm7/F"), Some(((6, -1), "m7", Some((3, 0)))));
        assert_eq!((chord("C6/9"), chord("F#"), chord("n.c.")), (Some(((0, 0), "6/9", None)), Some(((3, 1), "", None)), None));
    }
    #[test]
    fn lines_at_once_numbered_apart() {
        assert_eq!(numbered(&[(0, 10), (5, 8), (9, 12), (20, 30)]), [1, 2, 2, 1]);
    }
    #[test]
    fn a_beam_across_the_barline_begun_in_one_bar_ended_in_the_next() {
        use crate::model::{self, Input, InNote};
        let bars: Vec<Measure> = (0..2).map(|i| Measure { start: i * 2 * TPQ, len: 2 * TPQ, num: 2, den: 4 }).collect();
        let notes = (0..8).map(|i| InNote { s: i * TPQ / 2, e: (i + 1) * TPQ / 2, p: 72, look: (i == 4).then(|| "j".to_string()), ..Default::default() }).collect();
        let staves = model::build(&[Input { name: "Flute".into(), key: Some(0), notes, ..Default::default() }], &bars, &model::Opts::default());
        let (repeats, credits, breaks) = (Repeats::default(), Credits::default(), HashMap::new());
        let xml = write(&staves, &Score { bars: &bars, unmeasured: &[], syms: &[], tempos: &[], repeats: &repeats, credits: &credits, breaks: &breaks,
            folder: &|_| None, tempo_at: &|_| None, paper: Paper { w: 210.0, h: 297.0, margin: 15.0 }, staff_mm: 7.0 });
        let beams: Vec<&str> = xml.lines().filter(|l| l.contains("<note>")).map(|l| {
            let a = l.find("<beam number=\"1\">").map(|i| i + 17);
            a.map_or("", |a| &l[a..a + l[a..].find('<').unwrap()])
        }).collect();
        assert_eq!(beams, ["begin", "end", "begin", "continue", "continue", "end", "begin", "end"], "{xml}");
    }
    #[test]
    fn numbers_without_what_they_dont_need() {
        assert_eq!([120.0, 92.5, 66.666_67, 100.0].map(round2), ["120", "92.5", "66.67", "100"]);
    }
}
