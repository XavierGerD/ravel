//! Music theory: pitch spelling, key signatures, key detection, clefs, instruments
//! (hosts/reaper/scripts/ScoreEditor/score/theory.lua).

use crate::util::{idiv, imod};

pub const TPQ: i64 = 960;
pub const STEP_PC: [i64; 7] = [0, 2, 4, 5, 7, 9, 11];
pub const STEP_FIFTHS: [i64; 7] = [0, 2, 4, -1, 1, 3, 5];
const SHARP_ORDER: [usize; 7] = [3, 0, 4, 1, 5, 2, 6];
const FLAT_ORDER: [usize; 7] = [6, 2, 5, 1, 4, 0, 3];

/// step -> alteration (-1, 0, 1) for a key of `fifths` sharps (> 0) or flats (< 0)
pub fn key_alters(fifths: i64) -> [i64; 7] {
    let mut a = [0; 7];
    for i in 0..(fifths.abs().min(7) as usize) {
        if fifths > 0 { a[SHARP_ORDER[i]] = 1 } else { a[FLAT_ORDER[i]] = -1 }
    }
    a
}

/// `pitch` in the key of `fifths`: (step 0-6, alter -2..2, octave)
pub fn spell(pitch: i64, fifths: i64, minor: bool) -> (i64, i64, i64) {
    let pc = imod(pitch, 12);
    let alters = key_alters(fifths);
    let center = fifths + 2;
    let (raised6, raised7) = (fifths + 6, fifths + 8);
    let mut best: Option<(i64, i64, f64)> = None;
    for step in 0..7 {
        let a = imod(pc - STEP_PC[step] + 6, 12) - 6;
        if a.abs() <= 2 {
            let q = STEP_FIFTHS[step] + 7 * a;
            let cost = if a == alters[step] {
                -1.0
            } else if minor && (q == raised7 || q == raised6) {
                -0.5
            } else {
                (q - center).abs() as f64 + if a < 0 { 0.5 } else { 0.0 } + if a.abs() == 2 { 10.0 } else { 0.0 }
            };
            if best.map_or(true, |b| cost < b.2) {
                best = Some((step as i64, a, cost));
            }
        }
    }
    let (step, alter, _) = best.unwrap();
    (step, alter, idiv(pitch - alter - STEP_PC[step as usize], 12) - 1)
}

/// `pitch` written on `step`: (alteration, octave), or None
pub fn spell_as(pitch: i64, step: i64) -> Option<(i64, i64)> {
    let s = STEP_PC[step as usize];
    let a = imod(imod(pitch, 12) - s + 6, 12) - 6;
    if a.abs() > 2 { return None }
    Some((a, idiv(pitch - a - s, 12) - 1))
}

pub fn diatonic(step: i64, octave: i64) -> i64 { octave * 7 + step }

/// A clef: the diatonic number of its bottom line, its glyph, the line it sits on, its key
/// signature's offset from the treble clef's
pub struct Clef {
    pub bottom: i64,
    pub glyph: &'static str,
    pub anchor: i64,
    pub key_offset: i64,
    pub one_line: bool,
    pub drum: bool,
}

/// the clefs' names (T.CLEFS' keys)
pub const CLEF_NAMES: [&str; 6] = ["treble", "bass", "alto", "tenor", "percussion", "drumset"];

pub fn clef(name: &str) -> &'static Clef {
    static TREBLE: Clef = Clef { bottom: 30, glyph: "clefG", anchor: 2, key_offset: 0, one_line: false, drum: false };
    static BASS: Clef = Clef { bottom: 18, glyph: "clefF", anchor: 6, key_offset: -2, one_line: false, drum: false };
    static ALTO: Clef = Clef { bottom: 24, glyph: "clefC", anchor: 4, key_offset: -1, one_line: false, drum: false };
    static TENOR: Clef = Clef { bottom: 22, glyph: "clefC", anchor: 6, key_offset: 1, one_line: false, drum: false };
    // (the percussion clef's glyph is centred on its origin: on the middle line)
    static PERC: Clef = Clef { bottom: 30, glyph: "clefPerc", anchor: 4, key_offset: 0, one_line: true, drum: false };
    static DRUMSET: Clef = Clef { bottom: 30, glyph: "clefPerc", anchor: 4, key_offset: 0, one_line: false, drum: true };
    match name {
        "treble" => &TREBLE,
        "bass" => &BASS,
        "alto" => &ALTO,
        "tenor" => &TENOR,
        "percussion" => &PERC,
        "drumset" => &DRUMSET,
        _ => panic!("no clef {name}"),
    }
}

const SHARP_POS: [i64; 7] = [8, 5, 9, 6, 3, 7, 4];
const FLAT_POS: [i64; 7] = [4, 7, 3, 6, 2, 5, 1];
const TENOR_SHARP_POS: [i64; 7] = [1, 5, 2, 6, 3, 7, 4];

/// a key signature's glyphs ("sharp" / "flat") and their staff positions
pub fn key_signature(fifths: i64, clef_name: &str) -> Vec<(&'static str, i64)> {
    let c = clef(clef_name);
    let mut out = Vec::new();
    if c.one_line || c.drum { return out }
    for i in 0..(fifths.abs().min(7) as usize) {
        if fifths > 0 {
            let pos = if clef_name == "tenor" { TENOR_SHARP_POS[i] } else { SHARP_POS[i] + c.key_offset };
            out.push(("sharp", pos));
        } else {
            out.push(("flat", FLAT_POS[i] + c.key_offset));
        }
    }
    out
}

const MAJOR_PROFILE: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR_PROFILE: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
const TONIC_TO_FIFTHS: [i64; 12] = [0, 7, 2, -3, 4, -1, 6, 1, -4, 3, -2, 5];

fn correlate(hist: &[f64; 12], profile: &[f64; 12], tonic: usize) -> f64 {
    let n = 12.0;
    let (mut sx, mut sy, mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for i in 0..12 {
        let (x, y) = (hist[(i + tonic) % 12], profile[i]);
        sx += x; sy += y; sxx += x * x; syy += y * y; sxy += x * y;
    }
    let den = ((n * sxx - sx * sx) * (n * syy - sy * sy)).sqrt();
    if den > 0.0 { (n * sxy - sx * sy) / den } else { 0.0 }
}

/// the key of some notes (s, e, p): (fifths, minor), Krumhansl-Kessler
pub fn detect_key(notes: impl Iterator<Item = (i64, i64, i64)>) -> (i64, bool) {
    let mut hist = [0.0f64; 12];
    let mut total = 0.0;
    for (s, e, p) in notes {
        let w = (e - s).max(1) as f64;
        hist[imod(p, 12) as usize] += w;
        total += w;
    }
    if total == 0.0 { return (0, false) }
    let (mut best_r, mut best_fifths, mut best_minor) = (-2.0, 0, false);
    for tonic in 0..12 {
        let r = correlate(&hist, &MAJOR_PROFILE, tonic);
        if r > best_r { best_r = r; best_fifths = TONIC_TO_FIFTHS[tonic]; best_minor = false }
        let r = correlate(&hist, &MINOR_PROFILE, tonic);
        if r > best_r { best_r = r; best_fifths = TONIC_TO_FIFTHS[(tonic + 3) % 12]; best_minor = true }
    }
    if best_fifths > 6 { best_fifths -= 12 }
    (best_fifths, best_minor)
}

/// an instrument's conventions from its track's name
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub clef: Option<String>,
    pub shift: i64,
    pub grand: bool,
    pub octave_mark: Option<String>,
    pub perc: Option<i64>,
    // (set on an input's info by the editor: a keyboard's clefs and their changes)
    pub upper_clef: Option<String>,
    pub lower_clef: Option<String>,
}

fn info(clef: Option<&str>, shift: i64, grand: bool, octave_mark: Option<&str>, perc: Option<i64>) -> Info {
    Info { clef: clef.map(str::to_string), shift, grand, octave_mark: octave_mark.map(str::to_string), perc, ..Default::default() }
}

fn instruments() -> Vec<(&'static str, Info)> {
    let p = |n| info(Some("percussion"), 0, false, None, Some(n));
    let d = || info(Some("drumset"), 0, false, None, None);
    let c = |c, s| info(Some(c), s, false, None, None);
    let g = |s| info(None, s, true, None, None);
    vec![
        ("drum kit", d()), ("drum set", d()), ("drumset", d()), ("drums", d()),
        ("triangle", p(81)), ("bass drum", p(35)), ("snare", p(38)), ("side drum", p(38)),
        ("suspended cymbal", p(52)), ("finger cymbal", p(111)), ("cymbal", p(49)),
        ("tambourine", p(54)), ("wood block", p(105)), ("woodblock", p(105)), ("castanets", p(79)),
        ("claves", p(75)), ("tam-tam", p(48)), ("tamtam", p(48)), ("gong", p(56)),
        ("sleigh bells", p(78)), ("whip", p(99)), ("slapstick", p(99)), ("cowbell", p(85)),
        ("anvil", p(76)), ("ratchet", p(91)), ("bell tree", p(109)), ("bar chimes", p(108)),
        ("wind chimes", p(108)), ("maracas", p(87)), ("cabasa", p(89)), ("vibraslap", p(92)),
        ("whistle", p(93)), ("guiro", p(74)), ("shaker", p(98)),
        ("hand clap", p(71)), ("rain stick", p(110)), ("tom-tom", p(63)), ("timbales", p(96)),
        ("bongo", p(26)), ("conga", p(10)),
        ("piccolo", c("treble", -12)), ("glockenspiel", c("treble", -24)), ("crotales", c("treble", -24)),
        ("xylophone", c("treble", -12)), ("celesta", g(-12)),
        ("piano", g(0)), ("harp", g(0)), ("organ", g(0)), ("harpsichord", g(0)), ("marimba", g(0)),
        ("accordion", g(0)), ("keyboard", g(0)),
        ("contrabassoon", c("bass", 12)), ("contrabass", c("bass", 12)), ("double bass", c("bass", 12)),
        ("upright bass", c("bass", 12)), ("electric bass", c("bass", 12)), ("basses", c("bass", 12)),
        ("guitar", info(Some("treble"), 12, false, Some("8vb"), None)),
        ("tenor voice", info(Some("treble"), 12, false, Some("8vb"), None)),
        ("tenors", info(Some("treble"), 12, false, Some("8vb"), None)),
        ("viola", c("alto", 0)),
        ("cello", c("bass", 0)), ("bassoon", c("bass", 0)), ("bass trombone", c("bass", 0)),
        ("trombone", c("bass", 0)), ("tuba", c("bass", 0)), ("cimbasso", c("bass", 0)),
        ("euphonium", c("bass", 0)), ("timpani", c("bass", 0)), ("bass voice", c("bass", 0)),
        ("bass clarinet", c("treble", 0)), ("bassett", c("treble", 0)),
        ("bass flute", c("treble", 12)),
        ("bass", c("bass", 0)),
    ]
}

const ONE_STAFF: [&str; 17] = ["horn", "trumpet", "cornet", "flugelhorn", "flute", "oboe", "clarinet", "sax", "violin",
                               "fiddle", "soprano", "mezzo", "alto", "baritone", "voice", "vocal", "singer"];

/// does `key` start a word in the name (at its start, after a non-letter, or a capital)?
fn starts_word(name: &[u8], lname: &str, key: &str) -> bool {
    let mut i = 0;
    while let Some(a) = lname[i..].find(key).map(|p| p + i) {
        if a == 0 || !name[a - 1].is_ascii_alphabetic() || name[a].is_ascii_uppercase() { return true }
        i = a + 1;
    }
    false
}

/// an instrument's conventions from its name, or (unknown) its notes' range
pub fn instrument(name: &str, pitches: &[i64]) -> Info {
    let lname = name.to_ascii_lowercase();
    for (key, inf) in instruments() {
        if lname.contains(key) && (!inf.grand || starts_word(name.as_bytes(), &lname, key)) {
            return inf;
        }
    }
    let mut ps = pitches.to_vec();
    ps.sort();
    let median = if ps.is_empty() { 60 } else { ps[(ps.len() + 1) / 2 - 1] };
    let one = ONE_STAFF.iter().any(|k| lname.contains(k));
    if !one && !ps.is_empty() && ps[0] < 48 && ps[ps.len() - 1] > 72 {
        return info(None, 0, true, None, None);
    }
    info(Some(if median >= 57 { "treble" } else { "bass" }), 0, false, None, None)
}

/// a transposing instrument: semitones from sounding to written, its key's move in fifths, its
/// spellings' in steps
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Trans {
    pub semis: i64,
    pub fifths: i64,
    pub steps: i64,
}

pub fn transposition(name: &str) -> Option<Trans> {
    const T: [(&str, i64); 21] = [
        ("clarinet in a", 3), ("a clarinet", 3), ("clarinet in eb", -3), ("eb clarinet", -3), ("e-flat clarinet", -3),
        ("bass clarinet", 14), ("basset horn", 7), ("clarinet", 2),
        ("english horn", 7), ("cor anglais", 7), ("alto flute", 5),
        ("soprano sax", 2), ("alto sax", 9), ("tenor sax", 14), ("baritone sax", 21),
        ("trumpet in c", 0), ("c trumpet", 0), ("trumpet", 2), ("cornet", 2), ("flugelhorn", 2), ("horn", 7),
    ];
    let lname = name.to_ascii_lowercase();
    for &(k, semis) in &T {
        if lname.contains(k) {
            if semis == 0 { return None }
            let m = imod(semis, 12);
            let fifths = match m { 0 => 0, 2 => 2, 3 => -3, 5 => -1, 7 => 1, 9 => 3, _ => 0 };
            let steps = match m { 0 => 0, 2 => 1, 3 => 2, 5 => 3, 7 => 4, 9 => 5, _ => 0 };
            return Some(Trans { semis, fifths, steps });
        }
    }
    None
}

/// a key moved by some fifths, kept within 7 sharps or flats
pub fn move_key(fifths: i64, by: i64) -> i64 {
    let mut k = fifths + by;
    while k > 7 { k -= 12 }
    while k < -7 { k += 12 }
    k
}

// ---- key names, transposition intervals (theory.lua's T.key_name, T.transpose_interval, T.interval:
// docs/HOSTS.md phase 1; the Lua's gone since) ----

const MAJOR_NAMES: [&str; 15] = ["Cb", "Gb", "Db", "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#"];
const MINOR_NAMES: [&str; 15] = ["Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#", "G#", "D#", "A#"];

/// a key's name ("Bb major", "F# minor"); None outside -7..7 fifths (the Lua fails there)
pub fn key_name(fifths: i64, minor: bool) -> Option<String> {
    if !(-7..=7).contains(&fifths) { return None }
    let i = (fifths + 7) as usize;
    Some(if minor { format!("{} minor", MINOR_NAMES[i]) } else { format!("{} major", MAJOR_NAMES[i]) })
}

/// a sounding-to-written interval: semitones and letter steps (so that spelling is kept), and its
/// move on the line of fifths
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Interval { pub semis: i64, pub steps: i64, pub fifths: i64 }

/// an interval from its semitones and steps; None unless both are whole (and finite)
pub fn transpose_interval(semis: f64, steps: f64) -> Option<Interval> {
    if semis != semis.floor() || steps != steps.floor() || !semis.is_finite() || !steps.is_finite() { return None }
    let (semis, steps) = (semis as i64, steps as i64);
    Some(Interval { semis, steps, fifths: 7 * semis - 12 * steps })
}

/// the letter steps of an interval of n semitones (0 to 11): a minor second a step, the tritone an
/// augmented fourth
const INTERVAL_STEPS: [i64; 12] = [0, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6, 6];

/// the interval of a transposition by semis semitones (either way), spelled as INTERVAL_STEPS
pub fn interval(semis: i64) -> Interval {
    let n = semis.abs();
    let steps = 7 * (n / 12) + INTERVAL_STEPS[(n % 12) as usize];
    let steps = if semis < 0 { -steps } else { steps };
    Interval { semis, steps, fifths: 7 * semis - 12 * steps }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spelling() {
        assert_eq!(spell(66, 0, false), (3, 1, 4)); // F#4 in C
        assert_eq!(spell(70, 0, false), (6, -1, 4)); // Bb4
        assert_eq!(spell(66, 5, true), (3, 1, 4)); // (G# minor: F## is 67)
        assert_eq!(spell(67, 5, true), (3, 2, 4)); // F##4: the raised 7th
        assert_eq!(spell_as(74, 0), Some((2, 5))); // D5 as C##5
        assert_eq!(key_alters(2), [1, 0, 0, 1, 0, 0, 0]);
    }

    #[test]
    fn transposition_intervals() {
        let i = |semis| { let i = interval(semis); (i.semis, i.steps, i.fifths) };
        assert_eq!([i(0), i(2), i(7), i(6), i(14)], [(0, 0, 0), (2, 1, 2), (7, 4, 1), (6, 3, 6), (14, 8, 2)]);
        assert_eq!([i(-3), i(-12), i(-14)], [(-3, -2, 3), (-12, -7, 0), (-14, -8, -2)]);
        assert_eq!(transpose_interval(3.0, 2.0), Some(interval(3)));
        assert_eq!([transpose_interval(1.5, 1.0), transpose_interval(2.0, 0.25), transpose_interval(f64::INFINITY, 0.0)], [None; 3]);
    }

    #[test]
    fn instruments_by_name() {
        assert!(instrument("Piano", &[]).grand);
        assert_eq!(instrument("Violas", &[]).clef.as_deref(), Some("alto"));
        assert_eq!(instrument("Drum Kit", &[]).clef.as_deref(), Some("drumset"));
        // (one-line percussion: the note its new notes play; a bass clarinet is no bass drum)
        for (name, note) in [("Triangle", 81), ("Bass Drum", 35)] {
            assert_eq!((instrument(name, &[]).clef.as_deref(), instrument(name, &[]).perc), (Some("percussion"), Some(note)));
        }
        assert_eq!(instrument("Bass Clarinet", &[]).clef.as_deref(), Some("treble"));
        assert_eq!(key_signature(3, "drumset"), Vec::<(&str, i64)>::new());
        assert_eq!(transposition("Clarinet in Bb"), Some(Trans { semis: 2, fifths: 2, steps: 1 }));
        assert_eq!(transposition("Horn in F").unwrap().semis, 7);
        assert!([transposition("Trumpet in C"), transposition("Flute")].iter().all(Option::is_none));
    }

    #[test]
    fn names_abbreviated() {
        for (name, short) in [("Violins I", "Vln. I"), ("Flute 2", "Fl. 2"), ("Bass Clarinet", "B. Cl."), ("Cor Anglais", "C. A."), ("Alto Sax", "A. Sax."),
                              ("Harpsichord", "Hpd."), ("Harp", "Hp."), ("Choir Alto", "A."), ("Pad", "Pad"), ("Synthesizer", "Synt."), ("Mallets 3", "Mall. 3"),
                              ("Kalimba XVI", "Kali. XVI"), ("Pipe Organ  IV ", "Org. IV"), ("", "")] {
            assert_eq!(abbreviation(name), short, "{name}");
        }
    }
}

const ABBREVIATIONS: [(&str, &str); 55] = [
    ("soprano sax", "S. Sax."), ("alto sax", "A. Sax."), ("tenor sax", "T. Sax."), ("baritone sax", "Bar. Sax."),
    ("english horn", "E. Hn."), ("cor anglais", "C. A."), ("bass clarinet", "B. Cl."), ("contrabassoon", "Cbsn."),
    ("bass trombone", "B. Tbn."), ("bass flute", "B. Fl."), ("alto flute", "A. Fl."), ("bass drum", "B. D."),
    ("snare", "S. D."), ("cymbal", "Cym."), ("triangle", "Tri."), ("tambourine", "Tamb."),
    ("piccolo", "Picc."), ("flute", "Fl."), ("oboe", "Ob."), ("clarinet", "Cl."), ("bassoon", "Bsn."),
    ("horn", "Hn."), ("trumpet", "Tpt."), ("trombone", "Tbn."), ("tuba", "Tba."), ("euphonium", "Euph."),
    ("drum kit", "Dr."), ("drum set", "Dr."), ("drums", "Dr."),
    ("timpani", "Timp."), ("percussion", "Perc."), ("glockenspiel", "Glock."), ("xylophone", "Xyl."),
    ("marimba", "Mar."), ("vibraphone", "Vib."), ("tubular bells", "T. Bells"), ("celesta", "Cel."),
    ("harpsichord", "Hpd."), ("harp", "Hp."), ("piano", "Pno."), ("organ", "Org."), ("guitar", "Gtr."),
    ("violoncello", "Vc."), ("cello", "Vc."), ("viola", "Vla."), ("violin", "Vln."),
    ("contrabass", "Cb."), ("double bass", "Cb."), ("basses", "Cb."), ("saxophone", "Sax."),
    ("soprano", "S."), ("alto", "A."), ("tenor", "T."), ("baritone", "Bar."), ("bass", "B."),
];

/// the name's last word when it's a number or a roman numeral (Lua's "%s([%dIVX]+)%s*$")
fn trailing_number(name: &str) -> Option<(usize, &str)> {
    let t = name.trim_end_matches(|c: char| c.is_ascii_whitespace());
    let start = t.rfind(|c: char| !(c.is_ascii_digit() || c == 'I' || c == 'V' || c == 'X')).map_or(0, |i| i + 1);
    if start == t.len() || start == 0 || !t.as_bytes()[start - 1].is_ascii_whitespace() { return None }
    let mut ws = start - 1;
    while ws > 0 && t.as_bytes()[ws - 1].is_ascii_whitespace() { ws -= 1 }
    Some((ws, &t[start..]))
}

/// an instrument's abbreviation (page mode, after the first page): "Violins I" -> "Vln. I"
pub fn abbreviation(name: &str) -> String {
    let num = trailing_number(name);
    let lname = name.to_ascii_lowercase();
    let abbr = match ABBREVIATIONS.iter().find(|a| lname.contains(a.0)) {
        Some(a) => a.1.to_string(),
        None => {
            let base = match num { Some((ws, _)) => &name[..ws], None => name };
            if base.len() <= 5 { base.to_string() } else { format!("{}.", String::from_utf8_lossy(&base.as_bytes()[..4])) }
        }
    };
    match num { Some((_, n)) => format!("{abbr} {n}"), None => abbr }
}
