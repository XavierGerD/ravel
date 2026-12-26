//! The score's reading around its tracks' (once score/source.lua's S.collect; docs/HOSTS.md, phase 3): given
//! the tracks shown (shown.rs), a keyboard written as a folder of tracks found (its folder's name a grand
//! instrument's: one braced instrument, a staff per hand), each instrument's profile given the first time it's
//! seen (a profile's `given_to`: by_plugin.rs's seeds), and a key for each track's reading: what it's
//! read from, hashed, so a track is read again only when its key moved (its name, folders,
//! Score Editor data, items and their takes, MIDI, selection, the parameters of its plugins its profiles
//! watch (`dynamics_from`); a hand's other hands' too; the tempo map; and how many times the profiles were
//! read again, `profiles`: what differs from the MIDI, which notes are keyswitches and a drum set's kit go by
//! them). The seeds are worked out on a staged host, so the keys see them; the editor's frame makes
//! the writes (score_ffi's read_score). score_ffi/tests/collect.rs checks the keys move when what's read does.

use std::hash::{Hash, Hasher};

use score_host::{Host, Staged, Target, Track};

use crate::by_plugin::{self, DynamicsFrom, GivenTo};

use crate::profiles::{self, Value};
use crate::theory;

/// what a track keeps for the score that its reading depends on (source.lua's TRACK_DATA)
pub const TRACK_DATA: &[&str] = &["clef", "group", "clef_upper", "clef_lower", "key", "perc_pitch", "drum_map", "clefs", "clefs_upper", "clefs_lower",
                                   "ottava", "ottava_upper", "ottava_lower", "lyrics", "marks_dy", "marks_dy_upper", "marks_dy_lower",
                                   "dynamics_staff", "transposition", "pins_text", "abbr", "midi_profile", "cues"];
/// what a take keeps (source.lua's TAKE_DATA)
pub const TAKE_DATA: &[&str] = &["layer", "spell", "written", "cross", "voice", "grace", "notation", "ornament", "ornnotes", "ksnotes",
                                  "mark_repeats", "clefs", "clefs_upper", "clefs_lower", "ottava", "ottava_upper", "ottava_lower",
                                  "custom_marks", "lanes", "lanes_gen"];

/// a keyboard's hands: its folder's name and its tracks shown, in order
pub struct Hands { pub name: Vec<u8>, pub tracks: Vec<Track> }

/// S.collect's plan: each track's keyboard (an index into `hands`, two hands or more), the seeds' writes (track,
/// key without the "ScoreEditor." prefix, value), each track's reading key
pub struct Plan {
    pub hands: Vec<Hands>,
    pub hand_of: Vec<Option<usize>>,
    pub writes: Vec<(Track, String, Vec<u8>)>,
    pub keys: Vec<String>,
}

/// what the profiles there are ask of the plan: those given to instruments the first time they're seen, and the
/// plugins' parameters the tracks' readings depend on
#[derive(Default)]
pub struct Asks { pub given_to: Vec<(Vec<u8>, GivenTo)>, pub dynamics_from: Vec<DynamicsFrom> }
impl Asks {
    pub fn of(p: &crate::link::Profiles) -> Asks { Asks { given_to: p.given_to(), dynamics_from: p.dynamics_from() } }
}

/// a key's hash: two SipHashes apart, 128 bits
struct Key(std::collections::hash_map::DefaultHasher, std::collections::hash_map::DefaultHasher);
impl Key {
    fn new() -> Key {
        let mut b = std::collections::hash_map::DefaultHasher::new();
        0x5eed_u32.hash(&mut b);
        Key(std::collections::hash_map::DefaultHasher::new(), b)
    }
    fn put<T: Hash + ?Sized>(&mut self, v: &T) { v.hash(&mut self.0); v.hash(&mut self.1) }
    fn f(&mut self, v: f64) { self.put(&v.to_bits()) }
    fn done(&self) -> String { format!("{:016x}{:016x}", self.0.finish(), self.1.finish()) }
}

fn data(k: &mut Key, keys: &[&str], get: &dyn Fn(&str) -> Option<Vec<u8>>) {
    for key in keys {
        let v = get(&format!("ScoreEditor.{key}")).unwrap_or_default();
        k.put(&v.len());
        k.put(&v[..]);
    }
}

/// source.lua's items_key: each item's place, length, mute, loop and take; a MIDI take's offset,
/// rate, MIDI, Score Editor data and selected notes
fn items_key(h: &dyn Host, k: &mut Key, t: Track) -> Result<(), String> {
    for it in h.items(t).ok_or("collect: no items")? {
        for v in [it.pos, it.len, it.mute, it.loop_src] { k.f(v) }
        k.put(&it.take.map(|(c, _)| c.0 as usize));
        if let Some((clip, true)) = it.take {
            k.f(h.clip_value(clip, "D_STARTOFFS").unwrap_or(0.0));
            k.f(h.clip_value(clip, "D_PLAYRATE").unwrap_or(0.0));
            k.put(&h.midi_hash(clip));
            data(k, TAKE_DATA, &|key| h.clip_get_bytes(clip, key));
            k.put(&h.selected_notes(clip).ok_or("collect: no selection")?);
        }
        k.put("|");
    }
    Ok(())
}

/// a track's reading key (source.lua's track_key; map: the tempo map's own hash)
fn track_key(h: &dyn Host, t: Track, hand: Option<&Hands>, map: &str, asks: &Asks) -> Result<String, String> {
    let mut k = Key::new();
    k.put(map);
    k.put(&h.track_name_bytes(t));
    k.put(&by_plugin::watched(h, t, &asks.dynamics_from));
    let parent = h.track_parent(t);
    k.put(&parent.map(|p| p.0 as usize));
    k.put(&parent.and_then(|p| h.track_parent(p)).map(|p| p.0 as usize));
    data(&mut k, TRACK_DATA, &|key| h.track_get_bytes(t, key));
    items_key(h, &mut k, t)?;
    if let Some(hd) = hand {
        k.put(&hd.name);
        k.put(&hd.tracks.len());
        for &o in &hd.tracks {
            if o == t { continue }
            k.put(&(o.0 as usize));
            data(&mut k, TRACK_DATA, &|key| h.track_get_bytes(o, key));
            items_key(h, &mut k, o)?;
        }
    }
    // (its cues: the cued tracks' notes, their names)
    for c in crate::cues::cues(h, t) {
        for o in crate::cues::tracks(h, &c.from) {
            k.put(&h.track_name_bytes(o));
            data(&mut k, &["abbr"], &|key| h.track_get_bytes(o, key));
            items_key(h, &mut k, o)?;
        }
    }
    Ok(k.done())
}

/// the tempo map's hash (source.lua's map_key)
fn map_key(h: &dyn Host) -> Result<String, String> {
    let (bpm, num, markers) = h.tempo_map().ok_or("collect: no tempo map")?;
    let mut k = Key::new();
    k.f(bpm);
    k.put(&num);
    for m in markers { for v in m { k.f(v) } }
    Ok(k.done())
}

/// the keyboards of the tracks shown (tracks whose folder's name is a grand instrument's), and each
/// track's (none: not in one, or alone in it)
pub fn keyboards(h: &dyn Host, tracks: &[Track]) -> (Vec<Hands>, Vec<Option<usize>>) {
    let mut hands: Vec<(Track, Hands)> = Vec::new();
    for &t in tracks {
        let Some(p) = h.track_parent(t) else { continue };
        let name = h.track_name_bytes(p).unwrap_or_default();
        if !theory::instrument(&String::from_utf8_lossy(&name), &[]).grand { continue }
        match hands.iter_mut().find(|e| e.0 == p) {
            Some(e) => e.1.tracks.push(t),
            None => hands.push((p, Hands { name, tracks: vec![t] })),
        }
    }
    let hand_of: Vec<Option<usize>> = tracks.iter().map(|&t| {
        let p = h.track_parent(t)?;
        hands.iter().position(|e| e.0 == p && e.1.tracks.len() >= 2)
    }).collect();
    (hands.into_iter().map(|e| e.1).collect(), hand_of)
}

/// S.collect's plan for the tracks shown (in order)
pub fn plan(h: &dyn Host, tracks: &[Track], profiles: u32, asks: &Asks) -> Result<Plan, String> {
    let (hands, hand_of) = keyboards(h, tracks);
    // (the profiles given, staged: the keys read them as written)
    let staged = Staged::new(h);
    if !asks.given_to.is_empty() {
        for (i, &t) in tracks.iter().enumerate() {
            let group = match hand_of[i] { Some(g) => hands[g].tracks.clone(), None => vec![t] };
            for (on, key, value) in by_plugin::seeds(&staged, &asks.given_to, &group) {
                staged.stage(Target::Track(on), &format!("ScoreEditor.{key}"), value);
            }
        }
    }
    let map = format!("{} {profiles}", map_key(&staged)?);
    let mut keys = Vec::with_capacity(tracks.len());
    for (i, &t) in tracks.iter().enumerate() { keys.push(track_key(&staged, t, hand_of[i].map(|g| &hands[g]), &map, asks)?) }
    let writes = staged.writes().into_iter().filter_map(|(on, key, value)| match on {
        Target::Track(t) => Some((t, key.strip_prefix("ScoreEditor.").unwrap_or(&key).to_string(), value)),
        _ => None,
    }).collect();
    Ok(Plan { hands, hand_of, writes, keys })
}

/// ScoreCore_Collect's answer for the tracks shown (each with its index, which names it; -1 one
/// that isn't shown): "return { tracks = { index, ... }, hands = { { name =, index, ... }, ... },
/// hand_of = { [i] = hands' number }, writes = { { index, key, value }, ... }, keys = { ... } }"
pub fn plan_lua(p: &Plan, shown: &[(i64, Track)]) -> String {
    let index = |t: Track| shown.iter().find(|e| e.1 == t).map_or(-1, |e| e.0);
    let mut o = String::from("return {tracks={");
    for (i, _) in shown { o.push_str(&format!("{i},")) }
    o.push_str("},hands={");
    let s = |b: &[u8], o: &mut String| profiles::lua(&Value::Str(b.to_vec()), o);
    for hd in &p.hands {
        o.push_str("{name=");
        s(&hd.name, &mut o);
        for &t in &hd.tracks { o.push_str(&format!(",{}", index(t))) }
        o.push_str("},");
    }
    o.push_str("},hand_of={");
    for (i, g) in p.hand_of.iter().enumerate() { if let Some(g) = g { o.push_str(&format!("[{}]={},", i + 1, g + 1)) } }
    o.push_str("},writes={");
    for (t, key, value) in &p.writes {
        o.push_str(&format!("{{{},", index(*t)));
        s(key.as_bytes(), &mut o);
        o.push(',');
        s(value, &mut o);
        o.push_str("},");
    }
    o.push_str("},keys={");
    for k in &p.keys { o.push_str(&format!("\"{k}\",")) }
    o.push_str("}}");
    o
}
