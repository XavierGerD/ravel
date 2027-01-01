//! A MusicXML file read: what the editor keeps of it, in its own terms, before any
//! track is made of it (edits/import.rs does). Places are ticks from the file's first bar; pitches are the
//! ones that sound, their steps the concert ones. What the editor has nothing for is left out, the kinds
//! that matter counted (`left`), so that the user can be told.

use std::collections::{BTreeMap, HashMap};

use crate::drums::{self, Drum, DrumMap};
use crate::musicxml::{ARTICS, HEADS, KINDS, ORNAMENTS, STEPS, TYPES};
use crate::pages::Paper;
use crate::repeats::{self, Repeats};
use crate::time_symbols::Sym;
use crate::theory::{self, STEP_PC, TPQ};
use crate::util::{idiv, imod};
use crate::xml::Node;

/// a grace note's length: a 32nd, before its main note (as edits.rs has it)
const GRACE: i64 = TPQ / 8;

#[derive(Clone, Debug, PartialEq)]
pub struct Bar { pub start: i64, pub len: i64, pub num: i64, pub den: i64, /// its time signature isn't shown
    pub free: bool, /// its time signature drawn as C or ¢ (time symbol="common" or "cut")
    pub sym: Option<Sym> }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub s: i64,
    pub e: i64,
    pub pitch: i64,
    /// its step (0 C to 6 B), as concert pitch has it
    pub step: i64,
    /// 1 or 2
    pub voice: i64,
    /// the part's staff it's kept with (0-based)
    pub staff: usize,
    /// a grace note, before the chord at s: struck through ("a") or not ("p")
    pub grace: Option<char>,
    /// a drum's ghost note, in brackets
    pub ghost: bool,
}
/// a chord's markings, where it's struck
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chord {
    pub s: i64,
    pub e: i64,
    pub voice: i64,
    pub staff: usize,
    /// a pitch of it: what a text goes by
    pub pitch: i64,
    /// written on the staff above (-1) or below (1)
    pub cross: i64,
    /// CC15, 24, 25 and 102's (codes.rs)
    pub states: [i64; 4],
    /// an ornament, and where a trill's line ends
    pub ornament: Option<(&'static str, Option<i64>)>,
    /// (text, class, pitch): fingerings, a breath mark, a caesura
    pub texts: Vec<(String, &'static str, i64)>,
}
/// something at a place of a staff
#[derive(Clone, Debug, PartialEq)]
pub struct At<T> { pub tick: i64, pub staff: usize, pub what: T }
#[derive(Clone, Debug, PartialEq)]
pub struct Hairpin { pub t1: i64, pub t2: i64, pub staff: usize, pub dir: i32, pub text: bool }
#[derive(Clone, Debug, PartialEq)]
pub struct Lyric { pub tick: i64, pub staff: usize, pub verse: i64, pub text: String, pub hyphen: bool, pub extend: bool }

#[derive(Clone, Debug, Default)]
pub struct Part {
    pub name: String,
    pub short: String,
    /// the bracket it's in: its place among them, its name
    pub group: Option<(usize, String)>,
    pub staves: usize,
    pub notes: Vec<Note>,
    pub chords: Vec<Chord>,
    /// each staff's clefs, the first at 0
    pub clefs: Vec<At<&'static str>>,
    /// (bar, 0-based; fifths of the concert key)
    pub keys: Vec<(usize, i64)>,
    /// from what sounds to what's written: semitones, steps (none: the file doesn't say)
    pub transposition: Option<(i64, i64)>,
    pub lines: i64,
    /// drums the file writes otherwise than General MIDI's places
    pub drums: DrumMap,
    /// (its name; an accent goes with one that's a stress)
    pub dynamics: Vec<At<String>>,
    pub hairpins: Vec<Hairpin>,
    /// first and last chords' places
    pub slurs: Vec<(i64, i64, usize)>,
    pub pedals: Vec<(i64, i64, usize)>,
    pub ottavas: Vec<(i64, i64, usize, i64)>,
    pub lyrics: Vec<Lyric>,
    /// (text, class: "", rehearsal, chord)
    pub texts: Vec<At<(String, &'static str)>>,
    /// playing techniques: (CC, value)
    pub techniques: Vec<At<(i64, i64)>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tempo { pub tick: i64, pub qpm: f64, /// the beat it's counted in, where it's shown (quarter notes)
    pub beat: Option<f64>, /// gradually, to the next one
    pub ramp: bool }

#[derive(Clone, Debug, Default)]
pub struct Score {
    /// title, subtitle, composer, lyricist
    pub credits: [String; 4],
    /// a staff's height (mm)
    pub staff_mm: Option<f64>,
    pub paper: Option<Paper>,
    pub bars: Vec<Bar>,
    /// what follows a bar (0-based): "line" or "page"
    pub breaks: BTreeMap<usize, &'static str>,
    /// the changes of the concert key, as the first part with one has them
    pub keys: Vec<(usize, i64)>,
    pub tempos: Vec<Tempo>,
    /// notes held: from, to
    pub fermatas: Vec<(i64, i64)>,
    pub repeats: Repeats,
    pub parts: Vec<Part>,
    pub left: BTreeMap<&'static str, usize>,
}

fn clef(n: &Node) -> &'static str {
    match (n.word("sign").unwrap_or("G"), n.int("line")) {
        ("percussion", _) => "percussion",
        ("F", _) => "bass",
        ("C", Some(4 | 5)) => "tenor",
        ("C", Some(3) | None) => "alto",
        _ => "treble",
    }
}
/// a technique by its text: the CC and value it sets
fn technique(s: &str) -> Option<(i64, i64)> {
    let k = s.trim().trim_end_matches('.').to_ascii_lowercase();
    Some(match k.as_str() {
        "arco" | "ord" | "nat" => (18, 0), "pizz" | "pizzicato" => (18, 12), "snap pizz" => (18, 14), "col legno" => (18, 15), "harm" => (18, 16),
        "flz" | "flutter" => (18, 17), "sul tasto" => (18, 19), "sul pont" | "sul ponticello" => (18, 70),
        "straight mute" => (16, 50), "cup mute" => (16, 51), "bucket mute" => (16, 52), "harmon mute" => (16, 53), "plunger" => (16, 54),
        "con sord" | "con sordino" => (16, 55), "senza sord" | "senza sordino" | "open" => (16, 0),
        "vib" => (20, 5), "senza vib" => (20, 6), "molto vib" => (20, 18),
        _ => return None,
    })
}
/// a gradual change's words: slower (-1), faster (1)
fn gradual(s: &str) -> i32 {
    let k = s.trim().to_ascii_lowercase();
    if ["rit", "rall", "slowing", "allarg"].iter().any(|w| k.starts_with(w)) { -1 } else if ["accel", "string"].iter().any(|w| k.starts_with(w)) && !k.contains("strings") { 1 } else { 0 }
}
/// whether words are a tempo in words (Allegro, Andante con moto...): by their first word, drawn only
fn tempo_words(s: &str) -> bool {
    let first = s.split_whitespace().next().unwrap_or("").trim_end_matches(['.', ',', ';', ':']).to_lowercase();
    ["grave", "largo", "larghetto", "lento", "adagio", "adagietto", "andante", "andantino", "moderato", "allegretto", "allegro",
     "vivace", "vivacissimo", "vivo", "presto", "prestissimo", "maestoso"].contains(&first.as_str())
}
fn back_to_tempo(s: &str) -> bool { matches!(s.trim().trim_end_matches('.').to_ascii_lowercase().as_str(), "a tempo" | "tempo i" | "tempo primo" | "tempo 1") }
/// what a repeat's words say (repeats.rs's own)
fn sign(s: &str) -> Option<&'static str> {
    let k: String = s.to_ascii_lowercase().chars().filter(|c| !matches!(c, '.' | ' ')).collect();
    Some(match k.as_str() {
        "fine" => "fine", "tocoda" => "tocoda", "dc" | "dacapo" => "dc", "dcalfine" => "dc al fine", "dcalcoda" => "dc al coda",
        "ds" | "dalsegno" => "ds", "dsalfine" => "ds al fine", "dsalcoda" => "ds al coda", _ => return None,
    })
}

/// the shortest time signature as long as `len` that counts in `den`, or shorter notes
fn signature(len: i64, den: i64) -> Option<(i64, i64)> {
    let mut d = den.max(1);
    while d <= 64 { if len * d % (4 * TPQ) == 0 { return Some((len * d / (4 * TPQ), d)) } d *= 2 }
    None
}

/// a time element's signature (3+2/8: 5/8; 2/4+3/8: 7/8); None: unmeasured
fn time(n: &Node) -> Option<(i64, i64)> {
    let pairs: Vec<(i64, i64)> = n.all("beats").zip(n.all("beat-type")).filter_map(|(b, t)| {
        let b = b.text.split('+').map(|v| v.trim().parse::<i64>().ok()).sum::<Option<i64>>()?;
        Some((b, t.text.trim().parse::<i64>().ok().filter(|d| (1..=64).contains(d) && d.count_ones() == 1)?))
    }).collect();
    let den = pairs.iter().map(|p| p.1).max()?;
    Some((pairs.iter().map(|&(b, d)| b * den / d).sum(), den)).filter(|s| (1..=255).contains(&s.0))
}

/// a part's bars: a timewise file's too, its bars' parts put together
fn measures(root: &Node) -> Vec<(String, Vec<&Node>)> {
    let id = |n: &Node| n.attr("id").unwrap_or("").to_string();
    if root.name == "score-partwise" { return root.all("part").map(|p| (id(p), p.all("measure").collect())).collect() }
    let mut out: Vec<(String, Vec<&Node>)> = Vec::new();
    for (i, m) in root.all("measure").enumerate() {
        for p in m.all("part") {
            let k = out.iter().position(|o| o.0 == id(p)).unwrap_or_else(|| { out.push((id(p), Vec::new())); out.len() - 1 });
            if out[k].1.len() == i { out[k].1.push(p) }
        }
    }
    out
}

/// how far an element moves the place in its bar (divisions), and whether back
fn moves(n: &Node) -> f64 {
    let d = || n.num("duration").unwrap_or(0.0).max(0.0);
    match n.name.as_str() {
        "note" if n.at("chord").is_none() && n.at("grace").is_none() && n.at("cue").is_none() => d(),
        "forward" => d(),
        "backup" => -d(),
        _ => 0.0,
    }
}

/// the bars: as long as their time signature says, a pickup or another bar said to be incomplete as long as
/// what's in it
fn bars(parts: &[(String, Vec<&Node>)], numbers: &dyn Fn(usize) -> bool) -> Vec<Bar> {
    let n = parts.iter().map(|p| p.1.len()).max().unwrap_or(0);
    let mut div = vec![1.0; parts.len()];
    let (mut sig, mut free, mut sym, mut start) = (Some((4, 4)), false, None, 0);
    let mut out = Vec::with_capacity(n);
    for m in 0..n {
        let mut most: f64 = 0.0;
        for (k, p) in parts.iter().enumerate() {
            let mut at: f64 = 0.0;
            for e in p.1.get(m).into_iter().flat_map(|b| &b.kids) {
                if e.name == "attributes" {
                    if let Some(d) = e.num("divisions").filter(|&d| d > 0.0) { div[k] = d }
                    if let Some(t) = e.at("time") {
                        sig = time(t);
                        free = sig.is_none() || t.attr("print-object") == Some("no");
                        sym = t.attr("symbol").and_then(Sym::of);
                    }
                }
                at = (at + moves(e) / div[k]).max(0.0);
                most = most.max(at);
            }
        }
        let (num, den) = sig.unwrap_or((4, 4));
        let whole = num * 4 * TPQ / den;
        let filled = (most * TPQ as f64).round() as i64;
        // (to a 64th: tuplets rounded don't make a bar longer)
        let filled = (filled + TPQ / 32) / (TPQ / 16) * (TPQ / 16);
        let own = filled > 0 && filled != whole && (sig.is_none() || filled > whole || numbers(m));
        let (num, den, len) = match own.then(|| signature(filled, den)).flatten().filter(|s| s.0 <= 255) { Some((n, d)) => (n, d, filled), None => (num, den, whole) };
        out.push(Bar { start, len, num, den, free, sym: sym.filter(|s| s.sig() == (num, den)) });
        start += len;
    }
    out
}

/// a line being read, by its number: where it started
type Open<T> = HashMap<String, T>;

struct Reader<'a> { out: &'a mut Score, /// every part's tempo directions: (place, order in it, what)
    tempo: Vec<(i64, Word)> }
/// a tempo's directions: a tempo (its beat where it's shown), a gradual change's words, back to the tempo before
#[derive(Clone, Copy, Debug, PartialEq)]
enum Word { Tempo(f64, Option<f64>), Gradual(i32), Back }

impl Reader<'_> {
    fn left(&mut self, what: &'static str) { *self.out.left.entry(what).or_insert(0) += 1 }

    fn part(&mut self, list: &Node, group: Option<(usize, String)>, bars: &[&Node], first: bool) -> Part {
        let clean = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut p = Part { name: clean(list.word("part-name").unwrap_or("")), short: clean(list.word("part-abbreviation").unwrap_or("")), group, staves: 1, lines: 5, ..Part::default() };
        let midi: HashMap<&str, i64> = list.all("midi-instrument").filter_map(|m| Some((m.attr("id")?, m.int("midi-unpitched")? - 1))).collect();
        let mut seen: HashMap<i64, Drum> = HashMap::new();       // (a drum's first place: the file's)
        let mut div = 1.0;
        let mut trans: Option<(i64, i64)> = None;
        // (each voice's notes: by staff, how many; the chords as read, with their voice's name)
        let mut homes: BTreeMap<String, BTreeMap<usize, usize>> = BTreeMap::new();
        let mut chords: Vec<(Chord, String, Vec<Note>, Vec<usize>, bool)> = Vec::new();
        let mut tied: HashMap<(i64, usize), i64> = HashMap::new();
        let (mut slurs, mut wedges, mut dashes, mut ottavas, mut pedal): (Open<(i64, usize)>, Open<(i64, usize, i32)>, Open<(i64, usize, i32)>, Open<(i64, usize, i64)>, Option<(i64, usize)>) = Default::default();
        let mut trills: Vec<usize> = Vec::new();
        let mut words: Option<(i64, usize, i32)> = None;      // (a "cresc." just read: its dashes may follow)
        let mut endings: Option<usize> = None;
        let mut graces: Vec<(i64, i64, char, i64)> = Vec::new();   // (the last: which of them, a chord's the same)
        let mut glides: Vec<usize> = Vec::new();
        for (mi, bar) in bars.iter().enumerate() {
            let b = self.out.bars[mi].clone();
            let (mut at, mut last) = (0.0f64, 0.0f64);
            let place = |at: f64| b.start + ((at * TPQ as f64).round() as i64).clamp(0, b.len);
            graces.clear();
            for n in &bar.kids {
                match n.name.as_str() {
                    "attributes" => {
                        if let Some(d) = n.num("divisions").filter(|&d| d > 0.0) { div = d }
                        if let Some(k) = n.int("staves") { p.staves = p.staves.max(k.clamp(1, 8) as usize) }
                        if let Some(t) = n.at("transpose") {
                            let oct = t.int("octave-change").unwrap_or(0);
                            let semis = -(t.int("chromatic").unwrap_or(0) + 12 * oct);
                            // (its steps left out: as many as such an interval has)
                            let steps = t.int("diatonic").map_or_else(|| [0, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6, 6][imod(semis, 12) as usize] + 7 * idiv(semis, 12), |d| -(d + 7 * oct));
                            trans = Some((semis, steps));
                            p.transposition = p.transposition.or(trans);
                        }
                        if let Some(l) = n.int("staff-details/staff-lines") { p.lines = l }
                        for c in n.all("clef") {
                            // (a clef an octave up or down: written as far from what sounds)
                            if let Some(o) = c.int("clef-octave-change").filter(|&o| o != 0 && p.transposition.is_none()) { p.transposition = Some((-12 * o, -7 * o)) }
                            let staff = c.attr("number").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).max(1) - 1;
                            p.clefs.push(At { tick: place(at), staff, what: clef(c) });
                        }
                        if let Some(k) = n.int("key/fifths").filter(|k| (-7..=7).contains(k)) {
                            let concert = theory::transpose_interval(trans.map_or(0.0, |t| t.0 as f64), trans.map_or(0.0, |t| t.1 as f64)).map_or(k, |i| theory::move_key(k, -i.fifths));
                            p.keys.push((mi, concert));
                        }
                    }
                    "note" => {
                        let grace = n.at("grace");
                        let joins = n.at("chord").is_some();
                        let long = if grace.is_some() { 0.0 } else { n.num("duration").unwrap_or(0.0) / div };
                        if n.at("cue").is_some() { if !joins { self.left("cue notes") } continue }
                        let from = if joins && grace.is_none() { last } else { at };
                        if !joins && grace.is_none() { last = at; at += long }
                        let staff = n.int("staff").unwrap_or(1).clamp(1, p.staves as i64) as usize - 1;
                        let (s, e) = (place(from), place(from + long));
                        let list: Vec<&Node> = n.all("notations").flat_map(|x| &x.kids).collect();
                        if e > s && list.iter().any(|x| x.name == "fermata") { self.out.fermatas.push((s, e)) }
                        let (pitch, step) = if let Some(x) = n.at("pitch") {
                            let Some(step) = x.word("step").and_then(|w| STEPS.iter().position(|q| *q == w)) else { continue };
                            let alter = x.num("alter").unwrap_or(0.0);
                            if alter.fract() != 0.0 { self.left("quarter tones") }
                            let (semis, steps) = trans.unwrap_or((0, 0));
                            (12 * (x.int("octave").unwrap_or(4) + 1) + STEP_PC[step] + alter.trunc() as i64 - semis, imod(step as i64 - steps, 7))
                        } else if let Some(x) = n.at("unpitched") {
                            let step = x.word("display-step").and_then(|w| STEPS.iter().position(|q| *q == w)).unwrap_or(6) as i64;
                            let pos = theory::diatonic(step, x.int("display-octave").unwrap_or(4)) - theory::clef("treble").bottom;
                            let head = n.word("notehead").and_then(|w| HEADS.iter().find(|h| h.1 == w)).map(|h| h.0);
                            let open = n.all("notations").flat_map(|x| x.all("technical")).any(|t| t.at("open").is_some());
                            let own = n.at("instrument").and_then(|i| midi.get(i.attr("id")?).copied()).filter(|p| (0..=127).contains(p));
                            if let Some(d) = own.filter(|_| p.lines > 1) {
                                // (a head the editor has no name for: the drum's usual one)
                                let u = drums::usual(d);
                                let plain = n.word("notehead").is_none_or(|w| w == "normal");
                                seen.entry(d).or_insert(Drum { pos, head: if plain { None } else { head.or(u.head) }, ..u });
                            }
                            (own.or_else(|| theory::instrument(&p.name, &[]).perc.filter(|_| p.lines == 1)).unwrap_or_else(|| DrumMap::default().written(pos, head, open)), 0)
                        } else { continue };
                        if !(0..=127).contains(&pitch) { self.left("notes out of MIDI's range"); continue }
                        if let Some(g) = grace { 
                            let k = graces.last().map_or(0, |g| g.3 + i64::from(!joins));
                            graces.push((pitch, step, if g.attr("slash") == Some("yes") { 'a' } else { 'p' }, k));
                            continue
                        }
                        if e <= s { continue }
                        let ties: Vec<&str> = n.all("tie").filter_map(|t| t.attr("type")).collect();
                        let (stop, start) = (ties.contains(&"stop"), ties.contains(&"start"));
                        let voice = n.word("voice").unwrap_or("1").to_string();
                        let key = (pitch, staff);
                        // tied from the note before: that one goes on
                        let goes_on = stop && tied.get(&key).is_some_and(|&t| (t - s).abs() <= 2);
                        if goes_on {
                            if let Some(x) = chords.iter_mut().rev().flat_map(|c| c.2.iter_mut()).find(|x| x.pitch == pitch && (x.e - s).abs() <= 2) { x.e = e }
                        }
                        if start { tied.insert(key, e); } else { tied.remove(&key); }
                        if !joins || chords.last().is_none_or(|c| c.0.s != s) {
                            chords.push((Chord { s, e, staff, pitch, ..Chord::default() }, voice.clone(), Vec::new(), Vec::new(), false));
                            let own = &mut chords.last_mut().unwrap().2;
                            let n = graces.last().map_or(0, |g| g.3 + 1);
                            if s < n * GRACE { graces.clear(); self.out.left.entry("grace notes before the first bar").and_modify(|c| *c += 1).or_insert(1); }
                            own.extend(graces.drain(..).map(|g| { let s = s - (n - g.3) * GRACE; Note { s, e: s + GRACE, pitch: g.0, step: g.1, staff, grace: Some(g.2), ..Note::default() } }));
                        }
                        let ci = chords.len() - 1;
                        let c = &mut chords[ci];
                        c.3.push(staff);
                        if !goes_on {
                            c.4 = true;
                            c.0.pitch = pitch;
                            let ghost = n.at("unpitched").is_some() && n.at("notehead").is_some_and(|h| h.attr("parentheses") == Some("yes"));
                            c.2.push(Note { s, e, pitch, step, staff, ghost, ..Note::default() });
                        }
                        // its markings (a tied note's: the first one's)
                        let mut ornament = None;
                        for x in &list {
                            match x.name.as_str() {
                                "articulations" => for a in &x.kids {
                                    match a.name.as_str() {
                                        "breath-mark" => chords[ci].0.texts.push((",".into(), "breath", pitch)),
                                        "caesura" => chords[ci].0.texts.push(("//".into(), "caesura", pitch)),
                                        "spiccato" => chords[ci].0.states[0] = 4,
                                        "detached-legato" => { chords[ci].0.states[0] = 3; chords[ci].0.states[1] = 1 }
                                        k => match ARTICS.iter().find(|v| v.1 == k).map(|v| v.0) {
                                            Some("staccato") => chords[ci].0.states[0] = 3, Some("staccatissimo") => chords[ci].0.states[0] = 4, Some("tenuto") => chords[ci].0.states[1] = 1,
                                            Some("accent") => chords[ci].0.states[2] = 8, Some(_) => chords[ci].0.states[2] = 9, None => {}
                                        },
                                    }
                                },
                                "ornaments" => for a in &x.kids {
                                    match a.name.as_str() {
                                        "tremolo" => {
                                            let n = a.text.trim().parse::<i64>().unwrap_or(3).clamp(1, 3);
                                            chords[ci].0.states[3] = match a.attr("type") { Some("start") => n + 3, Some("stop") => 0, _ => n };
                                        }
                                        "wavy-line" if a.attr("type") == Some("start") => { trills.push(ci); ornament = Some("tl") }
                                        "wavy-line" if a.attr("type") == Some("stop") => for t in trills.drain(..) {
                                            chords[t].0.ornament = Some(("tl", Some(e)));
                                            if t == ci { ornament = None }
                                        },
                                        k => if let Some(o) = ORNAMENTS.iter().find(|v| v.1 == k) { if ornament.is_none() { ornament = Some(o.0) } },
                                    }
                                },
                                "technical" => for a in &x.kids {
                                    if a.name == "fingering" && !a.text.trim().is_empty() { chords[ci].0.texts.push((a.text.trim().to_string(), "fingering", pitch)) }
                                },
                                "arpeggiate" => ornament = Some("ar"),
                                "glissando" | "slide" if x.attr("type") == Some("start") && !glides.contains(&ci) => glides.push(ci),
                                _ => {}
                            }
                        }
                        let c = &mut chords[ci];
                        if let Some(o) = ornament { if c.0.ornament.is_none() { c.0.ornament = Some((o, None)) } }
                        // slurs: the ends first, a note may end one and start another by the same number
                        for x in list.iter().filter(|x| x.name == "slur" && x.attr("type") == Some("stop")) {
                            if let Some((t, staff)) = slurs.remove(x.attr("number").unwrap_or("1")) { if s > t { p.slurs.push((t, s, staff)) } }
                        }
                        for x in list.iter().filter(|x| x.name == "slur" && x.attr("type") == Some("start")) { slurs.insert(x.attr("number").unwrap_or("1").to_string(), (s, staff)); }
                        *homes.entry(voice).or_default().entry(staff).or_insert(0) += 1;
                        for l in n.all("lyric") {
                            let text = l.all("text").map(|t| t.text.trim()).collect::<Vec<_>>().join(" ");
                            if text.is_empty() { continue }
                            let verse = l.attr("number").and_then(|v| v.trim_end_matches(|c: char| !c.is_ascii_digit()).rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()).filter(|v| (1..=9).contains(v)).unwrap_or(1);
                            p.lyrics.push(Lyric { tick: s, staff, verse, text, hyphen: matches!(l.word("syllabic"), Some("begin" | "middle")), extend: l.at("extend").is_some() });
                        }
                    }
                    "direction" => {
                        let tick = place(at + n.num("offset").unwrap_or(0.0) / div);
                        let staff = n.int("staff").unwrap_or(1).clamp(1, p.staves as i64) as usize - 1;
                        let sound = n.at("sound");
                        let says = |k: &str| sound.and_then(|s| s.attr(k));
                        let mut tempo: Option<Option<f64>> = None;      // (one shown: the beat)
                        let mut qpm = says("tempo").and_then(|v| v.parse::<f64>().ok());
                        let mut jump = None;
                        for d in n.all("direction-type").flat_map(|t| &t.kids) {
                            let number = || d.attr("number").unwrap_or("1").to_string();
                            let kind = d.attr("type").unwrap_or("");
                            match d.name.as_str() {
                                "dynamics" => for x in &d.kids {
                                    let name = if x.name == "other-dynamics" { x.text.trim().to_string() } else { x.name.clone() };
                                    if !name.is_empty() { p.dynamics.push(At { tick, staff, what: name }) }
                                },
                                "wedge" => match kind {
                                    "crescendo" => { wedges.insert(number(), (tick, staff, 1)); }
                                    "diminuendo" => { wedges.insert(number(), (tick, staff, -1)); }
                                    "stop" => if let Some((t1, staff, dir)) = wedges.remove(&number()) { if tick > t1 { p.hairpins.push(Hairpin { t1, t2: tick, staff, dir, text: false }) } },
                                    _ => {}
                                },
                                "dashes" => match kind {
                                    "start" => if let Some(w) = words.take() { dashes.insert(number(), w); },
                                    "stop" => if let Some((t1, staff, dir)) = dashes.remove(&number()) { if tick > t1 { p.hairpins.push(Hairpin { t1, t2: tick, staff, dir, text: true }) } },
                                    _ => {}
                                },
                                "pedal" => match kind {
                                    "start" | "sostenuto" | "resume" => pedal = Some((tick, staff)),
                                    "change" => if let Some((t, s)) = pedal.replace((tick, staff)) { p.pedals.push((t, tick, s)) },
                                    "stop" => if let Some((t, s)) = pedal.take() { p.pedals.push((t, tick, s)) },
                                    _ => {}
                                },
                                "octave-shift" => match kind {
                                    "stop" => if let Some((t, s, dir)) = ottavas.remove(&number()) { if tick > t { p.ottavas.push((t, tick, s, dir)) } },
                                    "up" | "down" => match d.attr("size").unwrap_or("8") {
                                        "8" | "15" => { let n = if d.attr("size") == Some("15") { 2 } else { 1 }; ottavas.insert(number(), (tick, staff, if kind == "down" { n } else { -n })); }
                                        _ => self.left("22ma lines"),
                                    },
                                    _ => {}
                                },
                                "rehearsal" => p.texts.push(At { tick, staff, what: (clean(&d.text), "rehearsal") }),
                                "segno" => self.out.repeats.entry(mi).or_default().segno = true,
                                "coda" => if says("tocoda").is_none() { self.out.repeats.entry(mi).or_default().coda = true } else { jump = jump.or(Some("tocoda")) },
                                "metronome" => {
                                    let unit = d.word("beat-unit").and_then(|u| TYPES.iter().find(|t| t.1 == u)).map(|t| t.0 as f64 / TPQ as f64);
                                    if let Some(u) = unit {
                                        // (3/2: one dot; 7/4: two)
                                        let beat = u * (2.0 - 0.5f64.powi(d.all("beat-unit-dot").count() as i32));
                                        let per = d.word("per-minute").and_then(|s| s.split(|c: char| !c.is_ascii_digit() && c != '.').find_map(|v| v.parse::<f64>().ok()));
                                        if let Some(q) = per { if qpm.is_none() { qpm = Some(q * beat) } tempo = Some(Some(beat)) }
                                    }
                                }
                                "words" => {
                                    let s = clean(&d.text);
                                    let low = s.to_ascii_lowercase();
                                    let dir = if low.starts_with("cresc") { 1 } else if ["dim", "decresc"].iter().any(|w| low.starts_with(w)) { -1 } else { 0 };
                                    if s.is_empty() { continue }
                                    if dir != 0 { if let Some((t, st, d)) = words.replace((tick, staff, dir)) { p.hairpins.push(Hairpin { t1: t, t2: t, staff: st, dir: d, text: true }) } }
                                    else if let Some(w) = sign(&s) { jump = Some(w) }
                                    else if gradual(&s) != 0 { self.tempo.push((tick, Word::Gradual(gradual(&s)))) }
                                    else if back_to_tempo(&s) { if qpm.is_none() { self.tempo.push((tick, Word::Back)) } }
                                    else if s == "rubato" { p.texts.push(At { tick, staff, what: (s, "rubato") }) }
                                    else if tempo_words(&s) { p.texts.push(At { tick, staff, what: (s, "tempo") }) }
                                    else if let Some(t) = technique(&s) { p.techniques.push(At { tick, staff, what: t }) }
                                    else { p.texts.push(At { tick, staff, what: (s, "") }) }
                                }
                                _ => {}
                            }
                        }
                        // (a jump said only by what it plays)
                        let played = [("dacapo", "dc"), ("dalsegno", "ds"), ("tocoda", "tocoda"), ("fine", "fine")].into_iter().find(|k| says(k.0).is_some()).map(|k| k.1);
                        if let Some(w) = jump.or(played) {
                            let e = self.out.repeats.entry(mi).or_default();
                            if let Some((_, x)) = repeats::read(format!("0:{w};").as_bytes()).into_iter().next() {
                                (e.fine, e.to_coda, e.jump) = (e.fine || x.fine, e.to_coda || x.to_coda, e.jump.or(x.jump));
                            }
                        }
                        if let Some(q) = qpm.filter(|q| (5.0..=960.0).contains(q)) { self.tempo.push((tick, Word::Tempo(q, tempo.flatten()))) }
                    }
                    "sound" => if let Some(q) = n.attr("tempo").and_then(|v| v.parse::<f64>().ok()).filter(|q| (5.0..=960.0).contains(q)) {
                        self.tempo.push((place(at + n.num("offset").unwrap_or(0.0) / div), Word::Tempo(q, None)));
                    },
                    "harmony" => {
                        let note = |r: &Node, what: &str| -> Option<String> {
                            let alter = match r.int(&format!("{what}-alter")).unwrap_or(0) { a if a > 0 => "#".repeat(a as usize), a => "b".repeat(-a as usize) };
                            Some(format!("{}{alter}", r.word(&format!("{what}-step"))?))
                        };
                        let Some(root) = n.at("root").and_then(|r| note(r, "root")) else { continue };
                        let kind = n.at("kind").map_or(String::new(), |k| k.attr("text").map(String::from)
                            .unwrap_or_else(|| KINDS.iter().find(|x| x.1 == k.text.trim()).map_or(String::new(), |x| x.0.to_string())));
                        let bass = n.at("bass").and_then(|b| note(b, "bass")).map_or(String::new(), |b| format!("/{b}"));
                        let staff = n.int("staff").unwrap_or(1).clamp(1, p.staves as i64) as usize - 1;
                        p.texts.push(At { tick: place(at + n.num("offset").unwrap_or(0.0) / div), staff, what: (format!("{root}{kind}{bass}"), "chord") });
                    }
                    "print" if first && mi > 0 => {
                        let yes = |k: &str| n.attr(k) == Some("yes");
                        if let Some(k) = if yes("new-page") { Some("page") } else { yes("new-system").then_some("line") } { self.out.breaks.insert(mi - 1, k); }
                    }
                    "barline" if first => {
                        let left = n.attr("location") == Some("left");
                        if let Some(e) = n.at("ending") {
                            match e.attr("type") {
                                Some("start") => {
                                    let passes: Vec<u32> = e.attr("number").unwrap_or("1").split(|c: char| !c.is_ascii_digit()).filter_map(|v| v.parse().ok()).filter(|&v| v > 0).collect();
                                    if !passes.is_empty() { self.out.repeats.entry(mi).or_default().ending = Some(repeats::Ending { passes, bars: 1 }); endings = Some(mi) }
                                }
                                _ => if let Some(from) = endings.take() {
                                    let bars = mi + 1 - from - usize::from(left && mi > from);
                                    if let Some(e) = self.out.repeats.get_mut(&from).and_then(|s| s.ending.as_mut()) { e.bars = bars }
                                },
                            }
                        }
                        match n.at("repeat").and_then(|r| r.attr("direction").map(|d| (d, r.attr("times").and_then(|t| t.parse::<u32>().ok())))) {
                            Some(("forward", _)) => self.out.repeats.entry(mi).or_default().start = true,
                            Some((_, times)) => self.out.repeats.entry(mi).or_default().end = times.unwrap_or(2).max(2),
                            None => {}
                        }
                    }
                    _ => {}
                }
                if matches!(n.name.as_str(), "forward" | "backup") { at = (at + moves(n) / div).max(0.0) }
            }
        }
        if let Some((t, staff, dir)) = words { p.hairpins.push(Hairpin { t1: t, t2: t, staff, dir, text: true }) }
        for i in glides { if chords[i].0.ornament.is_none() { chords[i].0.ornament = Some(("gl", None)) } }
        // each voice's staff, the one most of its notes are on, and which of that staff's voices it is
        let home: HashMap<&String, usize> = homes.iter().map(|(v, l)| (v, l.iter().max_by_key(|x| (x.1, usize::MAX - x.0)).map_or(0, |x| *x.0))).collect();
        let rank = |v: &String, staff: usize| {
            let mut own: Vec<&String> = homes.keys().filter(|k| home[k] == staff).collect();
            own.sort_by_key(|k| (k.parse::<i64>().unwrap_or(i64::MAX), k.as_str()));
            own.iter().position(|k| *k == v).map_or(1, |k| 1 + k as i64 % 2)
        };
        for (mut c, voice, notes, on, struck) in chords {
            let own = home[&voice];
            // (all of it on the staff next to its voice's: written there from its own)
            let cross = on.iter().all(|&s| s == on[0]) && on[0] != own && on[0].abs_diff(own) == 1;
            let staff = |s: usize| if cross { own } else { s };
            c.voice = rank(&voice, staff(c.staff));
            c.cross = if cross { on[0] as i64 - own as i64 } else { 0 };
            c.staff = staff(c.staff);
            let ends = notes.iter().filter(|n| n.grace.is_none()).map(|n| n.e).max().unwrap_or(c.e);
            p.notes.extend(notes.into_iter().map(|n| Note { voice: if n.staff == on[0] || cross { c.voice } else { 1 }, staff: staff(n.staff), ..n }));
            c.e = c.e.max(ends);
            if struck { p.chords.push(c) }
        }
        for (pitch, d) in seen { p.drums = p.drums.with(pitch, Some(d)) }
        p.notes.sort_by_key(|n| n.s);
        p.chords.sort_by_key(|c| (c.s, c.voice));
        p
    }

    /// the tempos from every part's directions: a gradual change goes to the tempo after it, or a fifth of the
    /// way off where that's not the way it goes (a tempo)
    fn tempos(&mut self) {
        let mut list = std::mem::take(&mut self.tempo);
        list.sort_by_key(|t| t.0);
        // (the same in several parts, or a sound beside what's shown: once)
        let mut kept: Vec<(i64, Word)> = Vec::new();
        for (t, w) in list {
            let same = kept.iter_mut().rev().take_while(|k| k.0 == t).find(|k| match (k.1, w) {
                (Word::Tempo(a, _), Word::Tempo(b, _)) => (a - b).abs() < 0.01, (a, b) => std::mem::discriminant(&a) == std::mem::discriminant(&b) });
            match (same, w) { (Some(k), Word::Tempo(_, Some(_))) => k.1 = w, (Some(_), _) => {} (None, _) => kept.push((t, w)) }
        }
        let (mut out, mut now, mut before): (Vec<Tempo>, f64, Option<f64>) = (Vec::new(), 120.0, None);
        // (where a gradual change ends and another tempo starts: its goal just before it)
        fn put(out: &mut Vec<Tempo>, t: Tempo) {
            let n = out.len();
            if out.last().is_some_and(|l| l.tick == t.tick) { if n > 1 && out[n - 2].ramp { out[n - 1].tick -= TPQ / 64 } else { out.pop(); } }
            out.push(t);
        }
        let mut goal = None;
        for i in 0..kept.len() {
            let (tick, w) = kept[i];
            if goal.take_if(|g| *g <= i).is_some_and(|g| g == i) { continue }
            match w {
                Word::Tempo(qpm, beat) => { put(&mut out, Tempo { tick, qpm, beat, ramp: false }); now = qpm; before = None }
                Word::Back => if let Some(q) = before.take() { put(&mut out, Tempo { tick, qpm: q, beat: None, ramp: false }); now = q },
                Word::Gradual(dir) => {
                    let Some(k) = (i + 1..kept.len()).find(|&k| kept[k].0 > tick && !matches!(kept[k].1, Word::Gradual(_))) else { self.left("gradual tempo changes to nowhere"); continue };
                    let toward = match kept[k].1 { Word::Tempo(q, _) if (q - now) * dir as f64 > 0.05 => Some(q), _ => None };
                    match out.last_mut().filter(|l| l.tick == tick) { Some(l) => l.ramp = true, None => out.push(Tempo { tick, qpm: now, beat: None, ramp: true }) }
                    before = before.or(Some(now));
                    now = toward.unwrap_or(now * if dir < 0 { 0.8 } else { 1.25 });
                    out.push(Tempo { tick: kept[k].0, qpm: now, beat: None, ramp: false });
                    // (its goal read, unless it's shown: a tempo of its own then)
                    if toward.is_some() && matches!(kept[k].1, Word::Tempo(_, None)) { goal = Some(k) }
                }
            }
        }
        out.sort_by_key(|t| t.tick);
        self.out.tempos = out;
    }
}

/// a document's score
pub fn read(root: &Node) -> Result<Score, String> {
    if !matches!(root.name.as_str(), "score-partwise" | "score-timewise") { return Err("it isn't a MusicXML score".into()) }
    let list = measures(root);
    let incomplete = |m: usize| list.iter().filter_map(|p| p.1.get(m)).any(|b| b.attr("implicit") == Some("yes") || b.attr("number") == Some("0"))
        || root.name == "score-timewise" && root.all("measure").nth(m).is_some_and(|b| b.attr("implicit") == Some("yes"));
    let mut out = Score { bars: bars(&list, &incomplete), ..Score::default() };
    if out.bars.is_empty() { return Err("no bars in it".into()) }
    // (tenths to mm, tenths of one kept: a file's rounded ones)
    if let (Some(mm), Some(tenths)) = (root.num("defaults/scaling/millimeters"), root.num("defaults/scaling/tenths").filter(|t| *t > 0.0)) {
        let at = |k: &str| root.num(&format!("defaults/page-layout/{k}")).map(|v| (v * mm / tenths * 10.0).round() / 10.0);
        out.staff_mm = Some(mm * 40.0 / tenths).filter(|v| (3.0..=12.0).contains(v)).map(|v| (v * 100.0).round() / 100.0);
        let d = Paper::default();
        out.paper = at("page-width").zip(at("page-height")).map(|(w, h)| Paper::of(w, h, at("page-margins/left-margin").unwrap_or(d.margin)));
    }
    let text = |s: Option<&str>| s.unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    let by = |kind: &str| text(root.at("identification").and_then(|i| i.all("creator").find(|c| c.attr("type") == Some(kind))).map(|c| c.text.as_str()));
    let (work, movement) = (text(root.word("work/work-title")), text(root.word("movement-title")));
    let credit = |kind: &str| text(root.all("credit").find(|c| c.word("credit-type") == Some(kind)).and_then(|c| c.word("credit-words")));
    let title = [work.clone(), credit("title"), movement.clone()].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
    let subtitle = if !movement.is_empty() && movement != title { movement } else { credit("subtitle") };
    out.credits = [title, subtitle, by("composer"), by("lyricist")];
    // the brackets: the outermost ones, their parts
    let mut groups: HashMap<String, (usize, String)> = HashMap::new();
    let (mut open, mut n): (Option<String>, usize) = (None, 0);
    for e in root.at("part-list").into_iter().flat_map(|l| &l.kids) {
        let number = e.attr("number").unwrap_or("1");
        match (e.name.as_str(), e.attr("type")) {
            ("part-group", Some("start")) if open.is_none() && e.word("group-symbol").is_some_and(|s| matches!(s, "bracket" | "square")) => {
                open = Some(number.to_string());
                n += 1;
                groups.insert(format!("#{n}"), (n, text(e.word("group-name"))));
            }
            ("part-group", Some("stop")) if open.as_deref() == Some(number) => open = None,
            ("score-part", _) if open.is_some() => { let g = groups[&format!("#{n}")].clone(); groups.insert(e.attr("id").unwrap_or("").to_string(), g); }
            _ => {}
        }
    }
    let empty = Node::default();
    let mut r = Reader { out: &mut out, tempo: Vec::new() };
    let mut parts = Vec::new();
    for (k, (id, bars)) in list.iter().enumerate() {
        let entry = root.at("part-list").and_then(|l| l.all("score-part").find(|p| p.attr("id") == Some(id))).unwrap_or(&empty);
        let mut p = r.part(entry, groups.get(id).cloned(), bars, k == 0);
        if p.name.is_empty() { p.name = if list.len() == 1 { "Instrument".into() } else { format!("Instrument {}", k + 1) } }
        parts.push(p);
    }
    r.tempos();
    out.keys = parts.iter().find(|p| !p.keys.is_empty() && p.clefs.first().is_none_or(|c| c.what != "percussion")).map_or(Vec::new(), |p| p.keys.clone());
    let mut now = None;
    out.keys.retain(|k| now.replace(k.1) != Some(k.1));
    out.parts = parts;
    out.fermatas.sort_unstable();
    out.fermatas.dedup_by_key(|f| f.0);
    out.repeats.retain(|_, s| *s != repeats::Signs::default());
    Ok(out)
}
