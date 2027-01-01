//! The items of the score's right-click menus and of T, K and Q's: a note's (the radial menu's groups
//! too), a staff's, the clefs and tempo markings the bars' menus share (theirs: bars.rs), and the
//! custom markings' dictionary they list. Each item has the act it does, with its facts, as
//! actions.rs takes them (a staff menu's writes to its tracks' Score Editor data worked out here).
//! score_menus.rs opens them and has the item picked done.

use score_host::{Host, Track};
use serde_json::{json, Value};

use crate::drums::{self, Drum, DrumMap};
use crate::layout::StaffInfo;
use crate::model::ClefChange;
use crate::profiles::c_g;
use crate::radial::{Entry, Group};
use crate::theory::{self, key_name, TPQ};
use crate::track::{tonumber, Num};

const EXT: &str = "ScoreEditor.";
/// np.lua's CUSTOM_EFFECT_ORDER: the effects a custom marking can have
pub const CUSTOM_EFFECTS: [&str; 35] = [
    "none", "staccato", "staccatissimo", "legato", "tenuto", "accent", "marcato", "ordinary", "pizzicato", "arco", "snap_pizz",
    "col_legno", "harmonics", "flutter", "sul_tasto", "sul_pont", "con_sord", "straight_mute", "cup_mute",
    "bucket_mute", "harmon_mute", "plunger", "vibrato", "senza_vib", "molto_vib", "ppp", "pp", "p", "mp",
    "mf", "f", "ff", "fff", "fp", "sfz",
];
/// the dynamics a menu offers
pub(crate) const DYNAMICS: [&str; 10] = ["ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "fp", "sfz"];
/// np.lua's CC_RING and CC_TREMOLO
const CC_RING: i64 = 103;
const CC_TREMOLO: i64 = 102;
/// PV.OTTAVA
const OTTAVA: [(&str, i64); 5] = [("8va (written an octave lower)", 1), ("8vb (written an octave higher)", -1),
                                  ("15ma (written two octaves lower)", 2), ("15mb (written two octaves higher)", -2), ("None (remove the line)", 0)];
/// the staff menu's clefs (CLEF_CHOICES; STAFF_CLEFS, a grand staff's own)
pub(crate) const CLEF_CHOICES: [(&str, &str); 8] = [("auto", "Automatic"), ("treble", "Treble"), ("bass", "Bass"), ("alto", "Alto"),
                                         ("tenor", "Tenor"), ("percussion", "Percussion (one line)"), ("drumset", "Drum set (five lines)"), ("grand", "Grand staff (piano)")];
pub(crate) const STAFF_CLEFS: [(&str, &str); 4] = [("treble", "Treble"), ("bass", "Bass"), ("alto", "Alto"), ("tenor", "Tenor")];

// ---- an item ----

/// what an item does: an act, or the items of its submenu; a line between items, nothing
#[derive(Clone, Debug, PartialEq)]
pub enum Does { Act(Value), Sub(Vec<Item>), Line }
/// an item of a menu: what it says (a tab before its key), whether it's checked, or greyed out (it can't be
/// picked)
#[derive(Clone, Debug, PartialEq)]
pub struct Item { pub label: String, pub checked: bool, pub grayed: bool, pub does: Does }
impl Item {
    /// an act by its name, with its facts (an object)
    pub fn act(label: impl Into<String>, name: &str, mut facts: Value) -> Item {
        facts["act"] = json!(name);
        Item { label: label.into(), checked: false, grayed: false, does: Does::Act(facts) }
    }
    pub fn sub(label: impl Into<String>, items: Vec<Item>) -> Item { Item { label: label.into(), checked: false, grayed: false, does: Does::Sub(items) } }
    pub fn line() -> Item { Item { label: String::new(), checked: false, grayed: false, does: Does::Line } }
    pub fn when(mut self, on: bool) -> Item { self.checked = on; self }
    pub fn grayed(mut self, on: bool) -> Item { self.grayed = on; self }
}

/// a menu as gfx.showmenu takes it, and what each item that can be picked does (from 1: a submenu's
/// title and a line take no number)
pub fn shown(items: &[Item]) -> (String, Vec<Value>) {
    fn walk(items: &[Item], inside: bool, text: &mut Vec<String>, acts: &mut Vec<Value>) {
        for (i, it) in items.iter().enumerate() {
            let end = if inside && i + 1 == items.len() { "<" } else { "" };
            match &it.does {
                Does::Line => text.push(String::new()),
                Does::Sub(sub) => { text.push(format!(">{}", it.label)); walk(sub, true, text, acts) }
                Does::Act(a) => {
                    text.push(format!("{}{}{end}{}", if it.grayed { "#" } else { "" }, if it.checked { "!" } else { "" }, it.label));
                    acts.push(a.clone());
                }
            }
        }
    }
    let (mut text, mut acts) = (Vec::new(), Vec::new());
    walk(items, false, &mut text, &mut acts);
    (text.join("|"), acts)
}

/// a menu as the radial one takes it: its groups (named without their keys), what each one's choices do
/// (a group of no choices: what it does itself)
pub fn radial_groups(items: Vec<Item>) -> (Vec<Group>, Vec<Vec<Value>>) {
    let named = |l: &str| (Some(l.to_string()), l.split('\t').next().unwrap_or("").to_string());
    items.into_iter().filter_map(|it| {
        let (id, label) = named(&it.label);
        match it.does {
            Does::Line => None,
            Does::Act(a) => Some((Group { id, label, children: None }, vec![a])),
            Does::Sub(sub) => {
                let (entries, acts) = sub.into_iter().filter_map(|c| {
                    let (id, label) = named(&c.label);
                    match c.does { Does::Act(a) => Some((Entry { id, label }, a)), _ => None }
                }).unzip();
                Some((Group { id, label, children: Some(entries) }, acts))
            }
        }
    }).unzip()
}

// ---- the custom markings' dictionary ----

/// "%XX" as its byte (dictionary_unescape: gsub's "%%(%x%x)", left to right)
fn unescape(t: &[u8]) -> Vec<u8> {
    let (mut out, mut k) = (Vec::with_capacity(t.len()), 0);
    while k < t.len() {
        if t[k] == b'%' && k + 2 < t.len() && t[k + 1].is_ascii_hexdigit() && t[k + 2].is_ascii_hexdigit() {
            let hex = |c: u8| (c as char).to_digit(16).unwrap_or(0) as u8;
            out.push(hex(t[k + 1]) * 16 + hex(t[k + 2]));
            k += 3;
        } else {
            out.push(t[k]);
            k += 1;
        }
    }
    out
}

/// the custom markings' dictionary (PV.custom_dictionary_lua): each line of the project's
/// "custom_markings" ("[^\n]+") matching "^([^|]*)|([%w_%-]+)$", its label not empty, its effect one
/// of CUSTOM_EFFECTS; the label unescaped and the effect
pub fn custom_dictionary(h: &dyn Host) -> Vec<(Vec<u8>, String)> {
    let text = h.project_get_bytes("ScoreEditor", "custom_markings").unwrap_or_default();
    let mut out = Vec::new();
    for line in text.split(|&c| c == b'\n').filter(|l| !l.is_empty()) {
        let Some(bar) = line.iter().position(|&c| c == b'|') else { continue };
        let (label, effect) = (&line[..bar], &line[bar + 1..]);
        let word = |c: &u8| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-';
        if label.is_empty() || effect.is_empty() || !effect.iter().all(word) { continue }
        let effect = String::from_utf8_lossy(effect).into_owned();
        if CUSTOM_EFFECTS.contains(&effect.as_str()) { out.push((unescape(label), effect)) }
    }
    out
}

/// "Custom: <text>" as the menu shows it: | as /, CR, LF and tab as spaces
pub(crate) fn custom_label(text: &[u8]) -> Vec<u8> {
    let mut l = b"Custom: ".to_vec();
    l.extend(text.iter().map(|&c| match c { b'|' => b'/', b'\r' | b'\n' | b'\t' => b' ', c => c }));
    l
}

// ---- the entries the menus share ----

/// a clef from tick on, on this staff (1-based): each clef, and the change at the tick taken out (an
/// item for each change there)
pub fn clef_items(staff: usize, tick: i64, changes: &[ClefChange]) -> Vec<Item> {
    let mut out: Vec<Item> = STAFF_CLEFS.iter().map(|(k, label)| Item::act(*label, "clef", json!({ "staff": staff, "tick": tick, "clef": k }))).collect();
    out.extend(changes.iter().filter(|c| c.tick == tick).map(|_| Item::act("Remove the clef change", "clef", json!({ "staff": staff, "tick": tick }))));
    out
}

/// a tempo marking in words over the selected notes (its item, its dialog's title and prompt): drawn only, the
/// tempo is the project's or a tempo marking's
const TEMPO_TEXT: (&str, &str, &str) = ("Tempo text (Allegro, Andante...)...", "Tempo text", "Text");

/// the tempo markings, on bar m (none: on the bars or the notes selected; notes: there are some, to hold)
pub fn tempo_items(m: Option<i64>, notes: bool) -> Vec<Item> {
    let e = |label: &str, act: &str, mut facts: Value| { if let Some(m) = m { facts["m"] = json!(m) } Item::act(label, act, facts) };
    let mut out = vec![e("rit. (gradually slower)...", "ramp", json!({ "dir": -1 })), e("accel. (gradually faster)...", "ramp", json!({ "dir": 1 })),
                       e("a tempo", "a_tempo", json!({}))];
    if notes {
        for (label, by) in [("Fermata (held 1.5 times as long)", 1.5), ("Fermata (held twice as long)", 2.0), ("Fermata (held 3 times as long)", 3.0)] {
            out.push(e(label, "fermata", json!({ "factor": by })));
        }
    }
    out.push(e("rubato (text)", "rubato", json!({})));
    if notes {                                      // (written over the notes, as the staff's other texts are)
        out.push(Item::act(TEMPO_TEXT.0, "typed_text", json!({ "class": "tempo", "title": TEMPO_TEXT.1, "prompt": TEMPO_TEXT.2, "default": "" })));
    }
    out.push(e("Record rubato (play these bars on your keyboard)", "rubato_record", json!({})));
    out.push(e("Rubato from a recorded take (its item selected in REAPER)", "rubato_take", json!({})));
    out
}

/// whether a staff's clef can change along it (a percussion staff's can't)
pub(crate) fn own_clefs(clef: &str) -> bool { let c = theory::clef(clef); !c.one_line && !c.drum }

// ---- the note menu ----

/// a drum set's note's own items: the selected notes' drum, and how its MIDI note is written on this track
/// (every note of it); radial's: the drum and the head alone, a group each
fn drum_items(staff: usize, pitch: i64, map: &DrumMap, radial: bool) -> Vec<Item> {
    let now = map.at(pitch);
    let write = |label: String, d: Option<Drum>| Item::act(label, "drum_map", json!({ "staff": staff, "map": map.with(pitch, d).text() }));
    let sound = |list: &[i64]| -> Vec<Item> {
        list.iter().map(|&gm| Item::act(drums::gm_name(gm), "drum_sound", json!({ "pitch": map.playing(gm) })).when(now.like == gm)).collect()
    };
    let heads = || -> Vec<Item> { drums::HEADS.iter().map(|h| write(h.2.into(), Some(Drum { head: h.1, ..now })).when(now.head == h.1)).collect() };
    if radial { return vec![Item::sub("Drum", sound(&drums::KIT[..14])), Item::sub("Notehead", heads())] }
    let all: Vec<i64> = (35..=81).collect();
    vec![Item::sub(format!("Drum: {}", map.name(pitch)), vec![
        Item::sub("Change the selected notes to", sound(&all)),
        Item::line(),
        Item::sub(format!("Write MIDI note {pitch} as"), all.iter().map(|&gm| write(drums::gm_name(gm), Some(drums::usual(gm))).when(now.like == gm)).collect()),
        Item::sub("Notehead", heads()),
        Item::act("Ghost notes (in brackets)", "ghost", json!({})),
        Item::sub("Place on the staff", vec![write("Higher".into(), Some(Drum { pos: now.pos + 1, ..now })), write("Lower".into(), Some(Drum { pos: now.pos - 1, ..now }))]),
        Item::sub("Played by", vec![write("Hands (stem up)".into(), Some(Drum { foot: false, ..now })).when(!now.foot),
                                    write("Feet (stem down)".into(), Some(Drum { foot: true, ..now })).when(now.foot)]),
        Item::sub("Sign over it", drums::SIGNS.iter().map(|s| write(s.2.into(), Some(Drum { sign: s.1, ..now })).when(now.sign == s.1)).collect()),
        write(if map.has_kit() { "As its MIDI profile has it" } else { "As General MIDI has it" }.into(), None).grayed(!map.has(pitch)),
    ])]
}

/// the note a menu is opened on: its staff (1-based) and time, whether it starts a tie, whether its staff
/// is a keyboard instrument's, whether notes are selected; the staff it's drawn on, with its clef
/// (none: of no track); a drum set's: its MIDI note and the staff's drum map
pub struct OnNote<'a> { pub drum: Option<(i64, &'a DrumMap)>, pub staff: usize, pub tick: i64, pub tie: bool, pub keyboard: bool, pub notes: bool, pub drawn: Option<(usize, &'a StaffInfo)> }

/// its menu (radial: the radial one's groups)
pub fn note_menu(h: &dyn Host, n: &OnNote, radial: bool) -> Vec<Item> {
    let plain = |label: &str, name: &str| Item::act(label, name, json!({}));
    let one = |label: &str, name: &str, k: &str, v: Value| { let mut f = json!({}); f[k] = v; Item::act(label, name, f) };
    // (in the key where the note is)
    let accidental = |label: &str, by: i64| Item::act(label, "accidental", json!({ "alter": by, "staff": n.staff, "tick": n.tick }));
    let state = |label: &str, name: &str, cc: i64, v: i64| Item::act(label, "state", json!({ "name": name, "cc": cc, "value": v }));
    let artic = |label: &str, name: &str, states: &[(i64, i64)]| Item::act(label, "artic", json!({ "name": name, "states": states }));
    let look = |label: &str, kind: &str, value: Option<&str>| { let mut f = json!({ "kind": kind }); if let Some(v) = value { f["value"] = json!(v) } Item::act(label, "look", f) };
    let mut out = match n.drum {
        Some((pitch, map)) => drum_items(n.staff, pitch, map, radial),
        None => vec![Item::sub("Alterations", vec![accidental("Sharp", 1), accidental("Flat", -1), accidental("Double sharp", 2),
                                                   accidental("Double flat", -2), accidental("Natural", 0)])],
    };
    let mut values: Vec<Item> = [("Whole", 4 * TPQ), ("Half", 2 * TPQ), ("Quarter", TPQ), ("Eighth", TPQ / 2), ("Sixteenth", TPQ / 4),
                                 ("Thirty-second", TPQ / 8), ("Sixty-fourth", TPQ / 16)]
        .iter().map(|&(l, v)| one(l, "value", "dur", json!(v))).collect();
    values.push(one("Dotted", "value", "dots", json!("single-dot")));
    values.push(one("Double dotted", "value", "dots", json!("double-dot")));
    out.push(Item::sub("Note value", values));
    out.push(Item::sub("Articulation", vec![
        artic("Staccato", "staccato", &[(15, 3)]), artic("Staccatissimo", "staccatissimo", &[(15, 4)]), artic("Tenuto", "tenuto", &[(24, 1)]),
        artic("Accent", "accent", &[(25, 8)]), artic("Marcato", "marcato", &[(25, 9)]),
        artic("Clear articulations", "clear articulations", &[(15, 0), (24, 0), (25, 0)]),
        plain("Flip to the other side\tX on one", "flip_articulations"),
    ]));
    out.push(Item::sub("Technique", vec![
        state("pizz.", "pizz.", 18, 12), state("arco / ord.", "arco", 18, 0), state("col legno", "col legno", 18, 15),
        state("harmonics", "harmonics", 18, 16), state("sul tasto", "sul tasto", 18, 19), state("sul ponticello", "sul pont.", 18, 70),
        state("snap pizz.", "snap pizz.", 18, 14), state("flutter-tongue", "flutter", 18, 17),
        state("let ring", "let ring", CC_RING, 1), state("let ring off (ord.)", "let ring off", CC_RING, 0),
    ]));
    let mut custom: Vec<Item> = custom_dictionary(h).into_iter()
        .map(|(text, effect)| Item::act(String::from_utf8_lossy(&custom_label(&text)), "custom", json!({ "text": String::from_utf8_lossy(&text), "effect": effect }))).collect();
    custom.push(one("Add custom marking...", "add_marking", "apply", json!(true)));
    // (typed, or the text given)
    let typed = |label: &str, class: &str, title: &str, prompt: &str| Item::act(label, "typed_text", json!({ "class": class, "title": title, "prompt": prompt, "default": "" }));
    let mut written = vec![
        typed("Fingering...", "fingering", "Fingering", "Fingering"), typed("Chord symbol...", "chord", "Chord symbol", "Chord"),
        typed("Rehearsal mark...", "rehearsal", "Rehearsal mark", "Mark"), typed(TEMPO_TEXT.0, "tempo", TEMPO_TEXT.1, TEMPO_TEXT.2),
        Item::act("Breath mark", "text_mark", json!({ "text": ",", "class": "breath" })), Item::act("Caesura", "text_mark", json!({ "text": "//", "class": "caesura" })),
    ];
    if radial { written.extend(custom) }            // (the radial menu: one group, the custom ones after: 206)
    else { out.push(Item::sub("Custom marking", custom)) }
    out.push(Item::sub("Written marking", written));
    out.push(Item::sub("Mute", vec![
        state("con sord. / stopped", "con sord.", 16, 55), state("straight mute", "straight mute", 16, 50),
        state("cup mute", "cup mute", 16, 51), state("bucket mute", "bucket mute", 16, 52),
        state("harmon mute", "harmon mute", 16, 53), state("plunger", "plunger", 16, 54), state("open / senza sord.", "open", 16, 0),
    ]));
    out.push(Item::sub("Vibrato", vec![
        state("vib.", "vib.", 20, 5), state("senza vib.", "senza vib.", 20, 6), state("molto vib.", "molto vib.", 20, 18),
        state("ord.", "vibrato ord.", 20, 0),
    ]));
    out.push(Item::sub("Dynamic", DYNAMICS.iter().map(|d| one(d, "dynamic", "name", json!(d))).collect()));
    out.push(plain("Slur / remove slur\tS", "slur"));
    out.push(plain("Pedal / remove pedal\tP", "pedal"));
    let hairpins = vec![
        one("Crescendo\tH", "hairpin", "dir", json!(1)), one("Diminuendo\tShift+H", "hairpin", "dir", json!(-1)),
        Item::act("cresc. (text)", "hairpin", json!({ "dir": 1, "text": true })), Item::act("decresc. (text)", "hairpin", json!({ "dir": -1, "text": true })),
    ];
    if radial { out.push(Item::sub("Hairpin", hairpins)) } else { out.extend(hairpins) }
    out.push(plain(if n.tie { "Untie\tEnter" } else { "Tie to the next note\tEnter" }, "tie"));
    if n.drum.is_none() { out.push(Item::act("Respell (enharmonic)", "respell", json!({ "staff": n.staff, "tick": n.tick }))) }
    if n.keyboard {
        if radial { out.push(plain("Cross to the other staff\tCtrl+Shift+Down / Up", "cross")) }
        else {
            out.push(one("Cross to the staff below\tCtrl+Shift+Down", "cross", "dir", json!(1)));
            out.push(one("Cross to the staff above\tCtrl+Shift+Up", "cross", "dir", json!(-1)));
        }
    }
    out.push(plain("Delete\tDel", "delete_notes"));
    // (a clef change on the staff the note is drawn on: a cross-staff note's the other one)
    if let Some((si, s)) = n.drawn.filter(|(_, s)| own_clefs(&s.clef)) {
        out.push(Item::sub("Clef from here", clef_items(si, n.tick, &s.clef_changes)));
    }
    if n.drum.is_none() { out.push(Item::sub("8va / 8vb", ottava_items())) }
    if !radial {                                    // (Ctrl+L types them: 201)
        out.push(Item::sub("Lyrics", vec![plain("Type lyrics from here\tCtrl+L", "lyric_start"), plain("Remove the selected notes' lyrics", "lyric_remove")]));
    }
    out.push(Item::sub("Tremolo", vec![
        artic("1 stroke (8ths)", "tremolo", &[(CC_TREMOLO, 1)]), artic("2 strokes (16ths)", "tremolo", &[(CC_TREMOLO, 2)]),
        artic("3 strokes (unmeasured)", "tremolo", &[(CC_TREMOLO, 3)]),
        artic("Fingered, 1 stroke", "fingered tremolo", &[(CC_TREMOLO, 4)]), artic("Fingered, 2 strokes", "fingered tremolo", &[(CC_TREMOLO, 5)]),
        artic("Fingered, 3 strokes", "fingered tremolo", &[(CC_TREMOLO, 6)]), artic("None", "no tremolo", &[(CC_TREMOLO, 0)]),
    ]));
    out.push(Item::sub("Tempo", tempo_items(None, n.notes)));
    if !radial {                                    // (the radial menu leaves them to the toolbar: 200)
        out.push(Item::sub("Playback", vec![plain("Pull from MIDI (the selected notes as they play)", "pull"),
                                            plain("Push to MIDI (the selected notes as written)", "push"),
                                            plain("Quantize the selected notes (the score only)...", "quantize"),
                                            plain("Humanize the selected notes...", "humanize")]));
    }
    let ornament = |label: &str, kind: &str| one(label, "ornament", "kind", json!(kind));
    out.push(Item::sub("Ornament", vec![
        ornament("Trill", "tr"), plain("Trill with a line (over the selected notes)", "trill_line"), ornament("Mordent (upper)", "mo"),
        ornament("Mordent (lower)", "ml"), ornament("Turn", "tu"), ornament("Arpeggio", "ar"), ornament("Glissando to the next note", "gl"),
        plain("None", "ornament"),
    ]));
    out.push(Item::sub("Voice", vec![one("Voice 1\tCtrl+Alt+1", "voice", "v", json!(1)), one("Voice 2\tCtrl+Alt+2", "voice", "v", json!(2))]));
    let mut stem = vec![look("Up", "stem", Some("u")), look("Down", "stem", Some("d"))];
    if !radial { stem.push(plain("Flip\tX", "flip_stems")) }                    // (X flips them: 199)
    stem.push(look("Automatic", "stem", None));
    out.push(Item::sub("Stem", stem));
    out.push(Item::sub("Beam", vec![
        look("Break the beam before this note", "beam", Some("b")), look("Join the beam to the note before", "beam", Some("j")),
        look("The selected notes under one beam", "beam", Some("together")), look("Over the rests among the selected notes", "beam", Some("rests")),
        look("No beam (flags)", "beam", Some("n")), look("Automatic", "beam", None),
    ]));
    out
}

/// 8va, 8vb or none over what's selected
pub fn ottava_items() -> Vec<Item> { OTTAVA.iter().map(|&(l, dir)| Item::act(l, "ottava", json!({ "dir": dir }))).collect() }

// ---- the staff menu ----

/// string.format("%g", math.max(-4, gap + d)): integers wrap as Lua's do
fn gap_text(gap: Num, d: i64) -> String {
    let v = match gap { Num::I(g) => g.wrapping_add(d) as f64, Num::F(g) => g + d as f64 };
    c_g(if v > -4.0 { v } else { -4.0 }, 6)
}

/// The menu of staff si (1-based) among the staves shown: its key, clef, brace, performance, the room
/// under it by hand (default_gap: with none). places: each staff's track's place in the project (none:
/// no track)
pub fn staff_menu(h: &dyn Host, staves: &[StaffInfo], places: &[Option<i64>], si: usize, default_gap: f64) -> Result<Vec<Item>, String> {
    let place = |k: usize| places.get(k).copied().flatten();
    let staff = si.checked_sub(1).and_then(|k| staves.get(k)).ok_or("menus: no such staff")?;
    let t0 = place(si - 1).ok_or("menus: the staff has no track")?;
    let track: Track = h.track_at(t0 as i32).ok_or("menus: no such track")?;
    let get = |key: &str| h.track_get_bytes(track, &format!("{EXT}{key}")).unwrap_or_default();
    let (cur_key, cur_clef) = (get("key"), get("clef"));
    // (these staves' tracks: a brace's, a folder's)
    let grouped = |g: &str| -> Vec<i64> { (0..staves.len()).filter(|&k| staves[k].group.as_deref() == Some(g)).filter_map(place).collect() };
    // (the instrument's tracks: a keyboard instrument written as a folder shares its key and visibility)
    let mut all = vec![t0];
    let g = (0..staves.len()).rfind(|&k| place(k) == Some(t0)).and_then(|k| staves[k].group.as_deref());
    if let Some(g) = g.filter(|g| g.starts_with("folder:")) { for t in grouped(g) { if !all.contains(&t) { all.push(t) } } }
    let write = |label: String, w: Vec<Value>| Item::act(label, "staff_data", json!({ "writes": w }));
    let one = |label: &str, key: &str, value: &str| write(label.into(), vec![json!([t0, key, value])]);
    let each = |label: String, key: &str, value: &str| write(label, all.iter().map(|&t| json!([t, key, value])).collect());
    let name = |k: i64, minor: bool| key_name(k, minor).ok_or(format!("menus: no key {k}"));

    let mut keys = vec![each(format!("Automatic (detected: {})", name(staff.key, staff.minor == Some(true))?), "key", "").when(cur_key.is_empty())];
    for k in -7..=7 {
        let v = k.to_string();
        keys.push(each(format!("{} / {}", name(k, false)?, name(k, true)?), "key", &v).when(cur_key == v.as_bytes()));
    }
    let mut items = vec![Item::sub("Key signature", keys)];
    if let Some(part) = staff.grand_part {
        // (one staff of a grand staff: its own clef, or the instrument back on one staff)
        let which = if part == 1 { "upper" } else { "lower" };
        let mut sub: Vec<Item> = STAFF_CLEFS.iter().map(|(c, label)| one(label, &format!("clef_{which}"), c).when(staff.clef == *c)).collect();
        sub.push(Item::line());
        sub.push(one("One staff (automatic clef)", "clef", "single"));
        items.push(Item::sub(format!("Clef ({which} staff)"), sub));
        items.push(Item::line());
        items.push(Item::act("Split into R.H. and L.H. tracks (in a folder)", "split_hands", json!({ "track": t0, "shift": staff.shift })));
    } else {
        items.push(Item::sub("Clef", CLEF_CHOICES.iter().map(|(c, label)| {
            let on = cur_clef == c.as_bytes() || (cur_clef.is_empty() && *c == "auto");
            one(label, "clef", if *c == "auto" { "" } else { c }).when(on)
        }).collect()));
    }
    if theory::clef(&staff.clef).drum {
        items.push(Item::sub("Drum set", vec![
            Item::act("Hands and feet in two voices", "drum_voices", json!({ "staff": si, "two": true })),
            Item::act("All in one voice", "drum_voices", json!({ "staff": si, "two": false })),
            Item::line(),
            one(if staff.drums.has_kit() { "Every drum written as its MIDI profile has it" } else { "Every drum written as General MIDI has it" },
                "drum_map", "").grayed(staff.drums.is_empty()),
        ]));
    }
    // (grouping with the next instrument, a brace, or ungrouping; a keyboard's hands as a folder:
    // braced by the folder)
    match &staff.group {
        Some(g) if g.starts_with("folder:") => {}
        Some(g) => {
            items.push(Item::line());
            items.push(write("Ungroup (remove the brace)".into(), grouped(g).iter().map(|t| json!([t, "group", ""])).collect()));
        }
        None => {
            let mut k = si;                         // (past a grand staff)
            while k < staves.len() && place(k) == Some(t0) { k += 1 }
            if let Some(next) = place(k).filter(|&t| t != t0) {
                let group = &staves[k].group;
                let id = match group { Some(g) => g.clone(), None => h.track_guid(track).ok_or("menus: no GUID")? };
                let mut on = vec![t0];
                if let Some(g) = group { on.extend(grouped(g)) }
                on.push(next);
                items.push(Item::line());
                items.push(write("Group with the next instrument (brace)".into(), on.iter().map(|t| json!([t, "group", id])).collect()));
            }
        }
    }
    // (its performance: the MIDI's to the score, or the score's to the MIDI)
    items.push(Item::line());
    items.push(Item::act("Push to MIDI (this instrument, as written)", "push", json!({ "tracks": all })));
    items.push(Item::act("Pull from MIDI (this instrument, as it plays)", "pull", json!({ "tracks": all })));
    items.push(Item::act("Humanize this instrument...", "humanize", json!({ "tracks": all })));
    items.push(Item::act("Quantize this instrument's score...", "quantize", json!({ "tracks": all })));
    items.push(Item::line());
    items.push(Item::act("Split into tracks by articulation", "split_articulations", json!({ "track": t0 })));
    items.push(Item::line());
    items.push(if crate::parts::shown(h).is_empty() { Item::act("Show this instrument's part", "show_part", json!({ "tracks": all })) }
               else { Item::act("Back to the score", "show_part", json!({ "tracks": [] })) });
    items.push(each("Hide this instrument".into(), "hidden", "1"));
    let gap = Some(get("gap")).filter(|g| !g.is_empty()).and_then(|g| tonumber(&g)).unwrap_or(Num::F(default_gap));
    items.push(Item::line());
    items.push(Item::sub("Space below this staff", vec![one("More", "gap", &gap_text(gap, 1)), one("Less", "gap", &gap_text(gap, -1)), one("Automatic", "gap", "")]));
    // (its bars as a passage, its notes too: the staves under its brace)
    let last = |k: usize| k as i64 + staves[k - 1].brace.unwrap_or(1) - 1;
    let mut first = si;
    while first > 1 && staves[first - 2].brace.is_some() && last(first - 1) >= si as i64 { first -= 1 }
    items.push(Item::line());
    items.push(Item::act("Select this instrument (all its bars)", "select_staves", json!({ "s1": first, "s2": last(first) })));
    items.push(Item::line());
    items.push(Item::act("Instrument transposition...", "transposition", json!({ "name": staff.name, "tracks": all })));
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_as_its_shown() {
        let items = vec![Item::act("One", "a", json!({ "k": 1 })), Item::line(),
                         Item::sub("More", vec![Item::act("Two", "b", json!({})).when(true), Item::act("Three", "c", json!({})).when(true)]), Item::act("Four\tF", "d", json!({}))];
        let (text, acts) = shown(&items);
        assert_eq!(text, "One||>More|!Two|!<Three|Four\tF");
        assert_eq!(acts, [json!({ "act": "a", "k": 1 }), json!({ "act": "b" }), json!({ "act": "c" }), json!({ "act": "d" })]);
        let (groups, acts) = radial_groups(items);
        assert_eq!((groups.len(), groups[1].children.as_ref().unwrap().len(), groups[2].id.as_deref(), groups[2].label.as_str()), (3, 2, Some("Four\tF"), "Four"));
        assert_eq!(acts, [vec![json!({ "act": "a", "k": 1 })], vec![json!({ "act": "b" }), json!({ "act": "c" })], vec![json!({ "act": "d" })]]);
    }

    #[test]
    fn clefs_and_tempo_markings() {
        let at = |tick| ClefChange { tick, clef: "bass".into() };
        let clefs = clef_items(2, 960, &[at(0), at(960)]);
        assert_eq!((clefs.len(), &clefs[1].does), (5, &Does::Act(json!({ "act": "clef", "staff": 2, "tick": 960, "clef": "bass" }))));
        assert_eq!(clefs[4].does, Does::Act(json!({ "act": "clef", "staff": 2, "tick": 960 })), "the change there taken out");
        assert_eq!((tempo_items(None, false).len(), tempo_items(None, true).len()), (6, 10), "fermatas and tempo text on notes only");
        assert_eq!(tempo_items(Some(3), false)[0].does, Does::Act(json!({ "act": "ramp", "dir": -1, "m": 3 })));
    }

    #[test]
    fn a_drums_items() {
        let m = DrumMap::default().with(24, Some(drums::usual(36)));
        let (text, acts) = shown(&drum_items(2, 24, &m, false));
        assert!(text.starts_with(">Drum: Bass drum|>Change the selected notes to|Bass drum 2|!Bass drum|"), "{text}");
        assert!(text.ends_with("|<Closed (+)|<As General MIDI has it"), "{text}");
        assert_eq!(acts[1], json!({ "act": "drum_sound", "pitch": 24 }), "the note that plays it here");
        assert_eq!(acts.last(), Some(&json!({ "act": "drum_map", "staff": 2, "map": "" })));
        assert!(acts.contains(&json!({ "act": "drum_map", "staff": 2, "map": "24:1:x:f:-:36" })), "its head an x");
        assert_eq!(drum_items(1, 38, &m, true).len(), 2);
    }

    #[test]
    fn unescaping() {
        assert_eq!(unescape(b"a%7Cb%41"), b"a|bA");
        assert_eq!(unescape(b"%4"), b"%4");
        assert_eq!(unescape(b"%%41"), b"%A");
        assert_eq!(unescape(b"%zz"), b"%zz");
    }

    #[test]
    fn gaps() {
        assert_eq!(gap_text(Num::I(0), 1), "1");
        assert_eq!(gap_text(Num::I(-4), -1), "-4");
        assert_eq!(gap_text(Num::F(1.5), -1), "0.5");
        assert_eq!(gap_text(Num::I(i64::MAX), 1), "-4");
        assert_eq!(gap_text(Num::F(f64::INFINITY), 1), "inf");
        assert_eq!(gap_text(Num::F(1234567.0), 1), "1.23457e+06");
    }

    #[test]
    fn labels() {
        assert_eq!(custom_label(b"a|b\tc\r\n"), b"Custom: a/b c  ");
    }
}
