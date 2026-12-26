//! A drum set's staff (ROADMAP 191): what each MIDI note is written as there (its place, its head, the
//! sign over it, whether a foot plays it), and which MIDI note a place on the staff plays. General MIDI's
//! drums on their usual places (the Percussive Arts Society's), but for the ones a track writes otherwise:
//! its drum map, kept with it (ScoreEditor.drum_map) as "pitch:place:head:limb:sign:drum;...".

use std::collections::BTreeMap;

use crate::theory;
use crate::util::imod;

/// a head's kind: its letter in a kept map, the model's name (none: the usual oval), the menus'
pub const HEADS: [(char, Option<&str>, &str); 6] = [('o', None, "Normal"), ('x', Some("drumX"), "X"), ('c', Some("drumCircleX"), "Circled X"),
    ('d', Some("drumDiamond"), "Diamond"), ('t', Some("drumTriangle"), "Triangle"), ('p', Some("drumPlus"), "Plus")];
/// a sign over a note: its letter, its glyph, the menus' name
pub const SIGNS: [(char, Option<&str>, &str); 4] = [('-', None, "None"), ('o', Some("brassMuteOpen"), "Open (o)"),
    ('h', Some("brassMuteHalfClosed"), "Half open"), ('c', Some("brassMuteClosed"), "Closed (+)")];
/// a ghost note's: what a drum has in place of a spelling (a step, 0 to 6)
pub const GHOST: i64 = 7;
/// how loud a ghost note plays: this share of the velocity it would have
pub const GHOST_SHARE: f64 = 0.5;
/// a velocity made a ghost note's
pub fn ghost_vel(vel: i64) -> i64 { ((vel as f64 * GHOST_SHARE).round() as i64).clamp(1, 127) }
/// a ghost note's velocity as it was before it was one
pub fn unghost_vel(vel: i64) -> i64 { ((vel as f64 / GHOST_SHARE).round() as i64).clamp(1, 127) }
/// how far from the staff a drum can be written
const PLACES: (i64, i64) = (-6, 16);

/// how a MIDI note is written: its staff position (0 the bottom line), its head and the sign over it
/// (HEADS', SIGNS' names), whether a foot plays it (stem down), and the General MIDI note it's named after
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drum { pub pos: i64, pub head: Option<&'static str>, pub foot: bool, pub sign: Option<&'static str>, pub like: i64 }

/// General MIDI's drums: note, name, place, head's letter
const GM: [(i64, &str, i64, char); 47] = [
    (35, "Bass drum 2", 1, 'o'), (36, "Bass drum", 1, 'o'), (37, "Side stick", 5, 'x'), (38, "Snare", 5, 'o'), (39, "Hand clap", 5, 't'),
    (40, "Electric snare", 5, 'o'), (41, "Low floor tom", 2, 'o'), (42, "Closed hi-hat", 9, 'x'), (43, "High floor tom", 3, 'o'),
    (44, "Pedal hi-hat", -1, 'x'), (45, "Low tom", 4, 'o'), (46, "Open hi-hat", 9, 'x'), (47, "Low-mid tom", 6, 'o'),
    (48, "Hi-mid tom", 6, 'o'), (49, "Crash cymbal", 10, 'x'), (50, "High tom", 7, 'o'), (51, "Ride cymbal", 8, 'x'),
    (52, "China cymbal", 12, 'x'), (53, "Ride bell", 8, 'd'), (54, "Tambourine", 6, 'd'), (55, "Splash cymbal", 11, 'c'),
    (56, "Cowbell", 7, 't'), (57, "Crash cymbal 2", 11, 'x'), (58, "Vibraslap", 10, 'd'), (59, "Ride cymbal 2", 8, 'x'),
    (60, "High bongo", 8, 'o'), (61, "Low bongo", 6, 'o'), (62, "Mute high conga", 4, 'x'), (63, "Open high conga", 4, 'o'),
    (64, "Low conga", 2, 'o'), (65, "High timbale", 7, 'o'), (66, "Low timbale", 3, 'o'), (67, "High agogo", 9, 't'), (68, "Low agogo", 8, 't'),
    (69, "Cabasa", 6, 'x'), (70, "Maracas", 7, 'x'), (71, "Short whistle", 10, 't'), (72, "Long whistle", 11, 't'), (73, "Short guiro", 3, 'x'),
    (74, "Long guiro", 3, 'd'), (75, "Claves", 9, 'd'), (76, "High wood block", 6, 't'), (77, "Low wood block", 4, 't'),
    (78, "Mute cuica", 2, 'x'), (79, "Open cuica", 2, 'd'), (80, "Mute triangle", 12, 't'), (81, "Open triangle", 12, 't')];
/// the kit's drums, the likeliest first: where several share a place or a letter, the one meant
pub const KIT: [i64; 24] = [36, 38, 42, 49, 51, 50, 48, 45, 43, 41, 46, 44, 37, 53, 57, 47, 40, 35, 52, 55, 59, 39, 54, 56];

fn head(c: char) -> Option<&'static str> { HEADS.iter().find(|h| h.0 == c).and_then(|h| h.1) }
fn gm_row(pitch: i64) -> Option<&'static (i64, &'static str, i64, char)> { GM.iter().find(|d| d.0 == pitch) }
/// a MIDI note as General MIDI has it (one it has no drum for: on the middle line)
pub fn usual(pitch: i64) -> Drum {
    let (pos, h) = gm_row(pitch).map_or((4, 'o'), |d| (d.2, d.3));
    let sign = match pitch { 46 | 79 | 81 => SIGNS[1].1, _ => None };
    Drum { pos, head: head(h), foot: matches!(pitch, 35 | 36 | 44), sign, like: pitch }
}
/// a General MIDI drum's name (another note: its number)
pub fn gm_name(pitch: i64) -> String { gm_row(pitch).map_or_else(|| format!("MIDI note {pitch}"), |d| d.1.to_string()) }

/// the glyph of a drum's head, for a note's undotted value (Leland has no hollow x: a half note's cymbal is
/// an open diamond, as drum notation usually writes it)
pub fn glyph_of(head: &str, base: i64) -> &'static str {
    let k = if base >= 4 * theory::TPQ { 2 } else if base >= 2 * theory::TPQ { 1 } else { 0 };
    match head {
        "drumX" => ["noteheadXBlack", "noteheadDiamondHalf", "noteheadDiamondWhole"][k],
        "drumDiamond" => ["noteheadDiamondBlack", "noteheadDiamondHalf", "noteheadDiamondWhole"][k],
        "drumTriangle" => ["noteheadTriangleUpBlack", "noteheadTriangleUpWhite", "noteheadTriangleUpWhite"][k],
        "drumCircleX" => "noteheadCircleX",
        "drumPlus" => "noteheadPlusBlack",
        _ => ["noteheadBlack", "noteheadHalf", "noteheadWhole"][k],
    }
}
/// how far past its middle a head's stem starts, towards the stem's tip (spaces): the font's anchors
pub fn stem_from(glyph: &str, up: bool) -> f64 {
    match glyph {
        "noteheadXBlack" => 0.42,
        "noteheadTriangleUpBlack" | "noteheadTriangleUpWhite" => if up { -0.52 } else { 0.52 },
        "noteheadCircleX" | "noteheadPlusBlack" | "noteheadDiamondBlack" | "noteheadDiamondHalf" => 0.0,
        _ => 0.1,
    }
}

/// the setting a MIDI profile keeps its drum map in (its kit: the library's notes as drums), as a track keeps its own
pub const KIT_SETTING: &str = "drum_map";
/// a profile's kit, as it's kept (none: it has none)
pub fn kit_of(p: &crate::profiles::Profile) -> Option<Vec<u8>> {
    match p.setting(KIT_SETTING)? { crate::profiles::Value::Str(s) if !s.is_empty() => Some(s.clone()), _ => None }
}

/// a track's drum map: the notes it writes otherwise than its instrument's kit (its MIDI profile's drum map, set
/// with with_kit), and the kit's otherwise than General MIDI. What's kept with the track is its own alone (text)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrumMap { own: BTreeMap<i64, Drum>, kit: BTreeMap<i64, Drum> }

impl DrumMap {
    /// as it's kept (what can't be read of it left out)
    pub fn parse(text: &str) -> DrumMap {
        let one = |e: &str| -> Option<(i64, Drum)> {
            let f: Vec<&str> = e.split(':').collect();
            let [pitch, pos, h, limb, sign, like] = f[..] else { return None };
            let note = |s: &str| s.parse::<i64>().ok().filter(|p| (0..=127).contains(p));
            let letter = |s: &str| { let mut c = s.chars(); c.next().filter(|_| c.next().is_none()) };
            let (h, s) = (letter(h)?, letter(sign)?);
            Some((note(pitch)?, Drum { pos: pos.parse::<i64>().ok()?.clamp(PLACES.0, PLACES.1), head: HEADS.iter().find(|x| x.0 == h)?.1,
                                       foot: limb == "f", sign: SIGNS.iter().find(|x| x.0 == s)?.1, like: note(like)? }))
        };
        DrumMap { own: text.split(';').filter_map(one).collect(), kit: BTreeMap::new() }
    }
    /// this map over a kit (a MIDI profile's drum map, as it's kept): what the map doesn't say, the kit says
    pub fn with_kit(mut self, kit: &str) -> DrumMap { self.kit = DrumMap::parse(kit).own; self }
    /// its own notes, as they're kept
    pub fn text(&self) -> String {
        let letter = |l: &[(char, Option<&str>, &str)], v: Option<&str>| l.iter().find(|x| x.1 == v).map_or(l[0].0, |x| x.0);
        self.own.iter().map(|(p, d)| format!("{p}:{}:{}:{}:{}:{}", d.pos, letter(&HEADS, d.head), if d.foot { 'f' } else { 'h' }, letter(&SIGNS, d.sign), d.like))
            .collect::<Vec<_>>().join(";")
    }
    /// whether it has no notes of its own
    pub fn is_empty(&self) -> bool { self.own.is_empty() }
    /// whether it writes a note its own way
    pub fn has(&self, pitch: i64) -> bool { self.own.contains_key(&pitch) }
    /// whether it has a kit
    pub fn has_kit(&self) -> bool { !self.kit.is_empty() }
    /// whether it or its kit writes a note otherwise than General MIDI
    fn mapped(&self, pitch: i64) -> bool { self.own.contains_key(&pitch) || self.kit.contains_key(&pitch) }
    /// how a MIDI note is written
    pub fn at(&self, pitch: i64) -> Drum { self.own.get(&pitch).copied().unwrap_or_else(|| self.base(pitch)) }
    /// ...as its kit writes it (none: General MIDI)
    pub fn base(&self, pitch: i64) -> Drum { self.kit.get(&pitch).copied().unwrap_or_else(|| usual(pitch)) }
    pub fn name(&self, pitch: i64) -> String { gm_name(self.at(pitch).like) }
    /// this map with a note written so (none: as its kit, or General MIDI, has it)
    pub fn with(&self, pitch: i64, drum: Option<Drum>) -> DrumMap {
        let mut m = self.clone();
        match drum.map(|d| Drum { pos: d.pos.clamp(PLACES.0, PLACES.1), ..d }).filter(|d| *d != self.base(pitch)) {
            Some(d) => { m.own.insert(pitch, d); }
            None => { m.own.remove(&pitch); }
        }
        m
    }

    /// the notes that are drums here, the likeliest first (its own and its kit's before General MIDI's of the same drum)
    fn drums(&self) -> Vec<(i64, Drum)> {
        let mut l: Vec<(usize, bool, i64, Drum)> = (0..=127).filter(|p| self.mapped(*p) || gm_row(*p).is_some()).map(|p| {
            let d = self.at(p);
            (KIT.iter().position(|k| *k == d.like).unwrap_or(KIT.len()), !self.mapped(p), p, d)
        }).collect();
        l.sort_by_key(|x| (x.0, x.1, x.2));
        l.into_iter().map(|x| (x.2, x.3)).collect()
    }
    /// the note that plays a General MIDI drum here
    pub fn playing(&self, gm: i64) -> i64 { (0..=127).find(|&p| self.mapped(p) && self.at(p).like == gm).unwrap_or(gm) }
    /// the note a place on the staff plays: its drum, or the nearest one's (two as near: the higher)
    pub fn near(&self, pos: i64) -> i64 {
        // (min_by_key: the first of equals, the likeliest)
        self.drums().into_iter().min_by_key(|(_, d)| ((d.pos - pos).abs(), -d.pos)).map_or(38, |d| d.0)
    }
    /// the note a letter plays: the likeliest drum written on that letter (as on a treble staff)
    pub fn letter(&self, letter: &str) -> Option<i64> {
        let step = ["c", "d", "e", "f", "g", "a", "b"].iter().position(|l| *l == letter.to_ascii_lowercase())? as i64;
        self.drums().into_iter().find(|(_, d)| imod(theory::clef("treble").bottom + d.pos, 7) == step).map(|d| d.0)
    }
    /// the note `steps` places up or down: places with no drum passed over, no further than the last one
    pub fn stepped(&self, pitch: i64, steps: i64) -> i64 {
        if steps == 0 { return pitch }
        let (from, up) = (self.at(pitch).pos, steps.signum());
        let l = self.drums();
        let to = |past: bool| l.iter().map(|d| (d.1.pos - from) * up).filter(move |&k| k > 0 && (k >= steps.abs()) == past);
        let Some(k) = to(true).min().or_else(|| to(false).max()) else { return pitch };
        l.iter().find(|d| (d.1.pos - from) * up == k).map_or(pitch, |d| d.0)
    }
    /// the note a drum written at a place with a head is (a file's that says no MIDI note)
    pub fn written(&self, pos: i64, head: Option<&str>, open: bool) -> i64 {
        let l = self.drums();
        let at = |f: &dyn Fn(&Drum) -> bool| l.iter().find(|d| d.1.pos == pos && f(&d.1)).map(|d| d.0);
        let open = open || head == Some("drumCircleX");
        at(&|d| d.sign.is_some() == open && d.head == head).or_else(|| open.then(|| at(&|d| d.sign.is_some())).flatten())
            .or_else(|| at(&|d| d.head == head)).or_else(|| at(&|_| true)).unwrap_or(38)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_kit() {
        let m = DrumMap::default();
        assert_eq!([36, 38, 42, 49, 44].map(|p| (m.at(p).pos, m.at(p).head)), [(1, None), (5, None), (9, Some("drumX")), (10, Some("drumX")), (-1, Some("drumX"))]);
        assert_eq!((m.at(46).sign, m.at(42).sign, m.at(44).foot, m.at(38).foot), (Some("brassMuteOpen"), None, true, false));
        assert_eq!((m.at(20).pos, m.name(20), m.name(38)), (4, "MIDI note 20".into(), "Snare".into()));
        // (every place a drum is written on plays one written there)
        for p in 35..=81 { assert_eq!(m.at(m.near(m.at(p).pos)).pos, m.at(p).pos) }
        assert_eq!([1, 5, 9, 8, 10, 0, -9, 40].map(|p| m.near(p)), [36, 38, 42, 51, 49, 36, 44, 52]);
        assert_eq!(["f", "C", "g", "a", "e", "d", "b"].map(|l| m.letter(l)), [36, 38, 42, 49, 50, 48, 45].map(Some));
        assert_eq!(m.letter("h"), None);
    }

    #[test]
    fn steps_from_drum_to_drum() {
        let m = DrumMap::default();
        assert_eq!([(36, 1), (36, -1), (42, 1), (46, -1), (44, 1)].map(|(p, n)| m.stepped(p, n)), [41, 44, 49, 51, 36]);
        assert_eq!((m.stepped(38, 0), m.stepped(38, 99), m.stepped(38, -99), m.stepped(44, -1)), (38, 52, 44, 44));
    }

    #[test]
    fn a_map_of_its_own() {
        // (a kick on 24, the closed hi-hat a diamond)
        let m = DrumMap::default().with(24, Some(usual(36))).with(42, Some(Drum { head: Some("drumDiamond"), ..usual(42) }));
        assert_eq!(m.text(), "24:1:o:f:-:36;42:9:d:h:-:42");
        assert_eq!(DrumMap::parse(&m.text()), m);
        assert_eq!((m.near(1), m.letter("f"), m.playing(36), m.playing(38), m.name(24)), (24, Some(24), 24, 38, "Bass drum".into()));
        assert_eq!(m.near(9), 42, "still the closed one");
        assert!(m.with(24, None).with(42, Some(usual(42))).is_empty(), "as General MIDI has it: nothing kept");
        assert!(DrumMap::parse("x;1:2;200:1:o:h:-:36;24:1:q:h:-:36;24:1:oo:h:-:36").is_empty());
        assert_eq!(DrumMap::parse("24:99:x:h:c:36").at(24), Drum { pos: 16, head: Some("drumX"), foot: false, sign: Some("brassMuteClosed"), like: 36 });
    }

    #[test]
    fn a_files_drums() {
        let m = DrumMap::default();
        let x = Some("drumX");
        assert_eq!([(1, None, false), (5, None, false), (5, x, false), (9, x, false), (9, x, true), (9, Some("drumCircleX"), false), (20, None, false)]
                   .map(|(p, h, o)| m.written(p, h, o)), [36, 38, 37, 42, 46, 46, 38]);
    }

    #[test]
    fn a_track_over_its_kit() {
        // (the kit: the snare on 40 a diamond, the kick on 24; the track: the snare an x)
        let kit = DrumMap::default().with(40, Some(Drum { head: Some("drumDiamond"), ..usual(38) })).with(24, Some(usual(36))).text();
        let m = DrumMap::parse("40:5:x:h:-:38").with_kit(&kit);
        assert!(m.has_kit() && m.has(40) && !m.has(24));
        assert_eq!((m.at(40).head, m.at(24), m.at(42)), (Some("drumX"), usual(36), usual(42)), "its own, then the kit's, then General MIDI's");
        assert_eq!(m.text(), "40:5:x:h:-:38", "only its own kept");
        assert_eq!((m.playing(36), m.near(1), m.letter("f")), (24, 24, Some(24)), "the kit's kick is played and put in");
        let back = m.with(40, None);
        assert_eq!((back.text(), back.at(40).head), (String::new(), Some("drumDiamond")), "reset: back to the kit's, not General MIDI's");
        assert_eq!(m.with(24, Some(usual(36))).text(), m.text(), "as the kit has it: nothing of its own");
        assert!(DrumMap::parse("").with_kit("").is_empty() && !DrumMap::default().has_kit());
    }

    #[test]
    fn ghost_notes_play_softer() {
        assert_eq!([100, 80, 1, 127].map(ghost_vel), [50, 40, 1, 64]);
        assert_eq!([50, 40, 64, 100].map(unghost_vel), [100, 80, 127, 127], "back as loud, never past 127");
    }

    #[test]
    fn heads_by_value() {
        let q = theory::TPQ;
        assert_eq!([q, 2 * q, 4 * q].map(|b| glyph_of("drumX", b)), ["noteheadXBlack", "noteheadDiamondHalf", "noteheadDiamondWhole"]);
        for h in HEADS { for b in [q, 2 * q, 4 * q, 8 * q] { crate::glyphs::glyph(glyph_of(h.1.unwrap_or(""), b)); } }
        for s in SIGNS { if let Some(g) = s.1 { crate::glyphs::glyph(g); } }
    }
}
