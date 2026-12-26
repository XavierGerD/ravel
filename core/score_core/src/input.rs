//! One staff's input as the score reads it (score/source.lua's S.collect, its body for one track,
//! ported: docs/HOSTS.md, phase 3): its notes (S.notes), its instrument and clefs, what the track
//! keeps for the score (clef changes, ottavas, lyrics, markings moved by hand, hairpins as text,
//! the transposition), its CC lanes (S.ccs; a keyboard's hands' dynamics and pedal together), its
//! key and percussion note, the dynamics' staves and its custom markings. Through the host, the
//! Lua's step for step: tests/test_input_core.py compares the two. Which tracks are shown, a
//! keyboard's hands among them, the readings kept between rebuilds and the profiles seeded stay
//! with the Lua, which asks for a track's input when it changed.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use score_host::{Clip, Host, Track};

use crate::codes;
use crate::profiles::{self, Value};
use crate::source::{self, cc_order, CcEv, Keyswitches, SNote, ViewEv};
use crate::theory::{self, Info, TPQ};
use crate::track::{self, at, run, tonumber, Num};
use crate::util::lua_sort;

const EXT: &str = "ScoreEditor.";
/// np.lua's READ_CCS: the lanes the score reads
pub const READ_CCS: [i64; 11] = [15, 16, 18, 19, 20, 24, 25, 64, 102, 103, 111];
const CC_PEDAL: i64 = 64;

/// what reading a track needs of the core's own state: a take's keyswitch notes, its notation
/// lanes' view, whether the notation lanes are on
pub trait Reads {
    fn lanes_on(&self) -> bool;
    fn keyswitches(&mut self, clip: Clip) -> Option<Keyswitches>;
    fn view(&mut self, clip: Clip, lanes: &[i64]) -> (Vec<ViewEv>, bool);
    /// the drum map of a track's MIDI profile, as it's kept (drums.rs; none: no profile, or none in it)
    fn kit(&mut self, _t: Track) -> Option<Vec<u8>> { None }
}

/// a keyboard written as a folder of tracks: its name and its hands' tracks (those shown), in order
pub struct Hand { pub name: String, pub tracks: Vec<Track> }

fn ext_get(h: &dyn Host, t: Track, key: &str) -> Option<String> { h.track_get(t, &format!("{EXT}{key}")).filter(|v| !v.is_empty()) }
/// a value the input passes on as it is (a name, a group): its bytes
fn ext_bytes(h: &dyn Host, t: Track, key: &str) -> Option<Vec<u8>> { h.track_get_bytes(t, &format!("{EXT}{key}")).filter(|v| !v.is_empty()) }
fn ticks(qn: f64) -> i64 { (qn * TPQ as f64 + 0.5).floor() as i64 }
fn lua_str(b: &[u8], out: &mut String) { profiles::lua(&Value::Str(b.to_vec()), out) }

/// the lanes a track's takes keep (LN.list): READ_CCS and its dynamics CC, as lanes::lane_set
/// gives them (sorted, once each: the views are kept by them)
pub fn lane_list(dyn_cc: Option<i64>) -> Vec<i64> {
    let mut l = READ_CCS.to_vec();
    l.extend(dyn_cc);
    l.sort_unstable();
    l.dedup();
    l
}

/// a keyboard hand's clef from its track's name, else its notes' range (hand_clef)
fn hand_clef(name: &str, pitches: &[i64]) -> String {
    let l = name.to_ascii_lowercase().into_bytes();
    let hand = |c: u8| (0..l.len()).any(|i| l[i] == c && (at(&l, i + 1, b'h') || (at(&l, i + 1, b'.') && at(&l, i + 2, b'h'))));
    let has = |w: &str| l.windows(w.len()).any(|x| x == w.as_bytes());
    if hand(b'l') || has("left") { return "bass".into() }
    if hand(b'r') || has("right") { return "treble".into() }
    theory::instrument("", pitches).clef.unwrap_or_else(|| "treble".into())
}

/// np.lua's CUSTOM_EFFECTS, what reading needs of them: the CC and value an effect sets, or a
/// dynamic's name
pub(crate) fn custom_effect(name: &str) -> Option<(Option<i64>, Option<i64>, Option<&'static str>)> {
    const STATES: [(&str, i64, i64); 27] = [
        ("staccato", 15, 3), ("staccatissimo", 15, 4), ("legato", 15, 0), ("tenuto", 24, 1), ("accent", 25, 8),
        ("marcato", 25, 9), ("pizzicato", 18, 12), ("arco", 18, 0), ("snap_pizz", 18, 14), ("col_legno", 18, 15),
        ("harmonics", 18, 16), ("flutter", 18, 17), ("sul_tasto", 18, 19), ("sul_pont", 18, 70), ("con_sord", 16, 55),
        ("straight_mute", 16, 50), ("cup_mute", 16, 51), ("bucket_mute", 16, 52), ("harmon_mute", 16, 53),
        ("plunger", 16, 54), ("vibrato", 20, 5), ("senza_vib", 20, 6), ("molto_vib", 20, 18), ("sfz", 25, 8),
        ("ordinary", -1, -1), ("none", -1, -1), ("", -1, -1),
    ];
    const DYNAMICS: [&str; 9] = ["ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "fp"];
    if let Some(d) = DYNAMICS.iter().find(|d| **d == name) { return Some((None, None, Some(d))) }
    STATES.iter().find(|s| s.0 == name && !name.is_empty())
          .map(|&(_, cc, v)| if cc < 0 { (None, None, None) } else { (Some(cc), Some(v), None) })
}
/// an articulation written as text, in force from its note on: the lanes it sets, (CC, value). It lasts
/// until another text sets the same lane (a value of 0 only ends the one before)
pub(crate) fn text_lanes(effect: &str) -> &'static [(i64, i64)] {
    match effect {
        "staccato" => &[(15, 3)], "staccatissimo" => &[(15, 4)], "legato" => &[(15, 0)],
        "tenuto" => &[(24, 1)], "accent" => &[(25, 8)], "marcato" => &[(25, 9)],
        "ordinary" => &[(15, 0), (24, 0), (25, 0)],
        _ => &[],
    }
}

/// a custom marking (S.custom_marks's, and what S.collect adds)
struct Mark {
    ppq: Num, pitch: Num, effect: Option<Vec<u8>>, text: Vec<u8>, class: Option<Vec<u8>>,
    tick: i64, effect_cc: Option<i64>, effect_value: Option<i64>, upto: Option<i64>, keep: Option<Vec<i64>>,
}

/// S.custom_marks: "ppq|pitch|effect|label[|class];..."
fn custom_marks(text: &[u8]) -> Vec<Mark> {
    let mut out = Vec::new();
    for rec in text.split(|&c| c == b';').filter(|r| !r.is_empty()) {
        let Some(a) = run(rec, 0, |c| c.is_ascii_digit() || c == b'-' || c == b'.') else { continue };
        if !at(rec, a, b'|') { continue }
        let Some(b) = run(rec, a + 1, |c| c.is_ascii_digit() || c == b'-') else { continue };
        if !at(rec, b, b'|') { continue }
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'-';
        let c = run(rec, b + 1, word).unwrap_or(b + 1);
        if !at(rec, c, b'|') { continue }
        let (Some(ppq), Some(pitch)) = (tonumber(&rec[..a]), tonumber(&rec[a + 1..b])) else { continue };
        let rest = &rec[c + 1..];
        let (label, class) = match rest.iter().position(|&x| x == b'|') {
            Some(k) if k + 1 < rest.len() && rest[k + 1..].iter().all(|&x| word(x)) => (&rest[..k], Some(rest[k + 1..].to_vec())),
            _ => (rest, None),
        };
        let effect = &rec[b + 1..c];
        out.push(Mark { ppq, pitch, effect: (!effect.is_empty()).then(|| effect.to_vec()), text: unescape(label), class,
                        tick: 0, effect_cc: None, effect_value: None, upto: None, keep: None });
    }
    out
}
/// "%XX" as its byte (mark_unescape)
fn unescape(s: &[u8]) -> Vec<u8> {
    let (mut out, mut i) = (Vec::with_capacity(s.len()), 0);
    while i < s.len() {
        if s[i] == b'%' && i + 2 < s.len() && s[i + 1].is_ascii_hexdigit() && s[i + 2].is_ascii_hexdigit() {
            out.push(u8::from_str_radix(std::str::from_utf8(&s[i + 1..i + 3]).unwrap_or("0"), 16).unwrap_or(0));
            i += 3;
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    out
}

/// an event of the input's lanes and the track it's of (0 the staff's own, else its hand's number)
type Ev = (usize, CcEv);

/// what reading one track gives: the input (a Lua table's text), the score's end it reaches, its
/// default clef, and what S.ccs found on the way (by track: 0 its own, else its hand's number)
pub struct TrackInput { pub lua: String, pub last: i64, pub default_clef: String, pub no_profile: bool, pub diffs: Vec<(usize, i64, i64)> }

/// one staff's input (S.collect's body for one track; hand: the keyboard it is a hand of)
pub fn track_input(h: &dyn Host, r: &mut dyn Reads, t: Track, hand: Option<&Hand>) -> Result<TrackInput, String> {
    let name = h.track_name(t).unwrap_or_default();
    let notes: Vec<SNote> = source::track_notes(h, t, &mut |c| r.keyswitches(c));
    let pitches: Vec<i64> = notes.iter().map(|n| n.p).collect();
    let mut last = notes.iter().map(|n| n.e).fold(0, i64::max);
    let items = h.track_items(t);
    for &(_, clip) in &items {
        if let Some((_, e)) = h.clip_span(clip) { last = last.max(ticks(e)) }
    }
    let mut info: Info = theory::instrument(&name, &pitches);
    let clef = ext_get(h, t, "clef");
    let mut group = ext_bytes(h, t, "group");
    let parent = h.track_parent(t);
    let hand_index = hand.and_then(|hd| hd.tracks.iter().position(|&x| x == t)).map(|i| i + 1);
    let (mut shown, mut pedals) = (name.clone(), true);
    if let Some(hd) = hand {
        group = Some(format!("folder:{}", parent.and_then(|p| h.track_guid(p)).unwrap_or_default()).into_bytes());
        info = Info { clef: Some(hand_clef(&name, &pitches)), shift: 0, ..Default::default() };
        if hd.tracks.first() == Some(&t) { shown = hd.name.clone() }
        pedals = hd.tracks.last() == Some(&t);
    }
    let single = || theory::instrument("", &pitches).clef.unwrap_or_else(|| "treble".into());
    if group.is_some() && info.grand && clef.as_deref() != Some("grand") {
        info.grand = false;
        info.clef = Some(single());
    }
    let default_clef = if info.grand { "grand".to_string() } else { info.clef.clone().unwrap_or_else(|| "treble".into()) };
    match clef.as_deref() {
        Some("grand") => { info.grand = true; info.clef = None }
        Some("single") => { info.grand = false; info.clef = Some(single()) }
        Some(c) if theory::CLEF_NAMES.contains(&c) => { info.grand = false; info.clef = Some(c.to_string()) }
        _ => {}
    }
    let read = |reader: &str, which: &str| -> Result<String, String> {
        let t = track::read_lua(h, t, reader, which)?;
        Ok(t.strip_prefix("return ").unwrap_or(&t).to_string())
    };
    let mut extra: Vec<(&str, String)> = Vec::new();
    if info.grand {
        let valid = |k: &str| ext_get(h, t, k).filter(|c| theory::CLEF_NAMES.contains(&c.as_str()));
        info.upper_clef = valid("clef_upper");
        info.lower_clef = valid("clef_lower");
        extra.push(("upper_changes", read("clef_changes", "clefs_upper")?));
        extra.push(("lower_changes", read("clef_changes", "clefs_lower")?));
        extra.push(("upper_ottavas", read("ottavas", "ottava_upper")?));
        extra.push(("lower_ottavas", read("ottavas", "ottava_lower")?));
        extra.push(("lyrics", read("lyrics", "")?));
        for (k, w) in [("upper_mark_dy", "marks_dy_upper"), ("lower_mark_dy", "marks_dy_lower")] {
            if !track::mark_offsets(h, t, w).is_empty() { extra.push((k, read("mark_offsets", w)?)) }
        }
    } else {
        extra.push(("clef_changes", read("clef_changes", "clefs")?));
        extra.push(("ottavas", read("ottavas", "ottava")?));
        extra.push(("lyrics", read("lyrics", "")?));
        if !track::mark_offsets(h, t, "marks_dy").is_empty() { extra.push(("mark_dy", read("mark_offsets", "marks_dy")?)) }
    }
    let mut key = ext_get(h, t, "key").and_then(|k| tonumber(k.as_bytes()));
    let mut perc_pitch = None;
    if info.clef.as_deref() == Some("percussion") {
        let (mut count, mut best): (HashMap<i64, i64>, Option<i64>) = (HashMap::new(), None);
        for &p in &pitches {
            *count.entry(p).or_default() += 1;
            if best.is_none_or(|b| count[&p] > count[&b]) { best = Some(p) }
        }
        perc_pitch = Some(ext_get(h, t, "perc_pitch").and_then(|v| tonumber(v.as_bytes()))
                          .or(best.map(Num::I)).or(info.perc.map(Num::I)).unwrap_or(Num::I(60)));
        key = Some(Num::I(0));
    }

    // its lanes (S.ccs; the side effects kept here, by track)
    let dyn_cc = Some(codes::CC_DYNAMICS);
    let (mut no_profile, mut diffs) = (false, Vec::new());
    let ccs = |r: &mut dyn Reads, tr: Track, k: usize, wanted: &[i64], no_profile: &mut bool, diffs: &mut Vec<(usize, i64, i64)>| {
        let lanes = r.lanes_on().then(|| lane_list(Some(codes::CC_DYNAMICS)));
        let c = source::track_ccs(h, tr, wanted, lanes.as_deref(), &mut |clip, l| r.view(clip, l))?;
        if k == 0 && c.no_profile { *no_profile = true }        // (another hand's: found reading that hand)
        diffs.extend(c.diffs.iter().map(|&(cc, tick)| (k, cc, tick)));
        Ok::<_, String>(c)
    };
    let wanted = lane_list(dyn_cc);
    let c = ccs(r, t, 0, &wanted, &mut no_profile, &mut diffs)?;
    let own = |m: std::collections::BTreeMap<i64, Vec<CcEv>>| -> std::collections::BTreeMap<i64, Vec<Ev>> {
        m.into_iter().map(|(k, l)| (k, l.into_iter().map(|e| (0, e)).collect())).collect()
    };
    let (mut main, mut v2) = (own(c.main), own(c.v2));
    if !notes.iter().any(|n| n.voice == Some(2)) {           // (no voice 2: channel 2's CCs are everyone's)
        for (num, list) in std::mem::take(&mut v2) {
            let all = main.entry(num).or_default();
            all.extend(list);
            lua_sort(all, |a, b| cc_order(&a.1, &b.1));
        }
    }
    let mut dynamics_staff: Option<HashMap<i64, Num>> = (hand.is_some() || info.grand).then(HashMap::new);
    let entries = |text: Option<String>| -> Vec<Vec<u8>> {
        text.unwrap_or_default().into_bytes().split(|&c| c == b';').map(|s| s.to_vec()).collect::<Vec<_>>()
    };
    if let (true, None, Some(ds)) = (info.grand, hand, dynamics_staff.as_mut()) {
        let mut parts = entries(ext_get(h, t, "dynamics_staff"));
        parts.pop();                                          // (the text after the last ';')
        for raw in parts.into_iter().filter(|p| !p.is_empty()) {
            let Some(a) = run(&raw, 0, |c| c.is_ascii_digit() || c == b'-' || c == b'.') else { continue };
            if !(at(&raw, a, b':') && raw.len() == a + 2 && matches!(raw[a + 1], b'1' | b'2')) { continue }
            if let (Some(n), Some(part)) = (tonumber(&raw[..a]), tonumber(&raw[a + 1..])) {
                ds.insert((n.f() + 0.5).floor() as i64, part);
            }
        }
    }
    if let Some(hd) = hand {
        let mut assigned: HashMap<i64, usize> = HashMap::new();
        for (hi, &ht) in hd.tracks.iter().enumerate() {
            let mut parts = entries(ext_get(h, ht, "dynamics_staff"));
            parts.pop();
            for raw in parts.into_iter().filter(|p| !p.is_empty()) {
                let Some(a) = run(&raw, 0, |c| c.is_ascii_digit() || c == b'-' || c == b'.') else { continue };
                if let Some(n) = tonumber(&raw[..a]) { assigned.insert((n.f() + 0.5).floor() as i64, hi + 1); }
            }
        }
        // (ipairs({ dyn_cc, CC_PEDAL }): none at all without a dynamics CC)
        if let Some(d) = dyn_cc {
            for num in [d, CC_PEDAL] {
                let (mut merged, mut seen): (Vec<Ev>, HashSet<(i64, i64)>) = (Vec::new(), HashSet::new());
                for (hi, &ht) in hd.tracks.iter().enumerate() {
                    let list: Vec<Ev> = if ht == t {
                        main.get(&num).cloned().unwrap_or_default()
                    } else {
                        let c = ccs(r, ht, hi + 1, &[num], &mut no_profile, &mut diffs)?;
                        c.main.get(&num).map(|l| l.iter().map(|&e| (hi + 1, e)).collect()).unwrap_or_default()
                    };
                    for e in list { if seen.insert((e.1.t, e.1.v)) { merged.push(e) } }
                }
                lua_sort(&mut merged, |a, b| a.1.t < b.1.t);
                if merged.is_empty() { main.remove(&num); } else { main.insert(num, merged); }
            }
        }
        if let Some(ds) = dynamics_staff.as_mut() {
            for (tick, hi) in assigned { ds.insert(tick, Num::I(hi as i64)); }
        }
    }
    let mut pins: HashSet<i64> = track::text_pins(h, t).into_iter().collect();
    for &ht in hand.map(|hd| hd.tracks.as_slice()).unwrap_or(&[]) {
        if ht != t { pins.extend(track::text_pins(h, ht)) }
    }

    // its custom markings, each take's in order
    let mut marks: Vec<(usize, Mark)> = Vec::new();
    for &(_, clip) in &items {
        let text = h.clip_get_bytes(clip, &format!("{EXT}custom_marks")).unwrap_or_default();
        let mut list = custom_marks(&text);
        lua_sort(&mut list, |a, b| a.ppq.f() < b.ppq.f());
        let tick_of = |ppq: f64| ticks(h.clip_qn(clip, ppq).unwrap_or(0.0));
        let repeats = codes::mark_repeats(&h.clip_get(clip, &format!("{EXT}mark_repeats")).unwrap_or_default());
        let item_end = h.clip_span(clip).map(|(_, e)| ticks(e)).unwrap_or(0);
        let stops: Vec<f64> = list.iter().map(|m| m.ppq.f()).collect();
        let effects: Vec<Option<String>> = list.iter().map(|m| m.effect.as_ref().map(|e| String::from_utf8_lossy(e).into_owned())).collect();
        for (k, m) in list.iter_mut().enumerate() {
            let ppq = m.ppq.f();
            m.tick = tick_of(ppq);
            let effect = effects[k].as_deref().and_then(custom_effect);
            if let Some((cc, value, dynamic)) = effect {
                m.effect_cc = cc.or(if dynamic.is_some() { dyn_cc } else { None });
                m.effect_value = value.or_else(|| dynamic.and_then(|n| codes::dynamic_value(n).or((n == "fp").then_some(127))));
            }
            if let Some(&(lane, _)) = text_lanes(effects[k].as_deref().unwrap_or("")).first().filter(|l| l.1 != 0) {
                let stop = ((k + 1)..stops.len())
                    .find(|&j| text_lanes(effects[j].as_deref().unwrap_or("")).iter().any(|l| l.0 == lane) && stops[j] > ppq + 0.5).map(|j| stops[j]);
                m.upto = Some(match stop { Some(s) => tick_of(s), None => item_end });
                let mut keep = Vec::new();
                for rp in &repeats {
                    if rp.cc != lane as f64 { continue }
                    let Some(rq) = rp.ppq else { return Err("input: a mark repeat without a place".into()) };
                    if rq >= ppq - 2.0 && stop.is_none_or(|s| rq < s - 2.0) { keep.push(tick_of(rq)) }
                }
                m.keep = (!keep.is_empty()).then_some(keep);
            }
        }
        marks.extend(list.into_iter().map(|m| (0, m)));
    }

    // the input as a Lua table
    let mut o = String::from("{name=");
    lua_str(shown.as_bytes(), &mut o);
    if let Some(a) = ext_bytes(h, t, "abbr") { o.push_str(",short="); lua_str(&a, &mut o) }
    o.push_str(",notes=");
    o.push_str(source::notes_lua(&notes).strip_prefix("return ").unwrap_or(""));
    o.push_str(",info={");
    let _ = write!(o, "shift={}", info.shift);
    for (k, v) in [("clef", &info.clef), ("octave_mark", &info.octave_mark), ("upper_clef", &info.upper_clef), ("lower_clef", &info.lower_clef)] {
        if let Some(v) = v { let _ = write!(o, ",{k}="); lua_str(v.as_bytes(), &mut o) }
    }
    if info.grand { o.push_str(",grand=true") }
    if let Some(p) = info.perc { let _ = write!(o, ",perc={p}"); }
    for (k, v) in &extra { let _ = write!(o, ",{k}={v}"); }
    o.push('}');
    if let Some(k) = key { o.push_str(",key="); k.lua(&mut o) }
    let _ = write!(o, ",transposition={}", read("transposition", "")?);
    if let Some(g) = &group { o.push_str(",group="); lua_str(g, &mut o) }
    if let Some(p) = perc_pitch { o.push_str(",perc_pitch="); p.lua(&mut o) }
    if info.clef.as_deref() == Some("drumset") {
        if let Some(m) = ext_bytes(h, t, "drum_map") { o.push_str(",drums="); lua_str(&m, &mut o) }
        if let Some(k) = r.kit(t).filter(|k| !k.is_empty()) { o.push_str(",kit="); lua_str(&k, &mut o) }
    }
    let _ = write!(o, ",dynamics=true,pedals={pedals},ghosts={{}}");
    let folder = parent.and_then(|p| if hand.is_some() { h.track_parent(p) } else { Some(p) }).and_then(|p| h.track_guid(p));
    if let Some(f) = folder { o.push_str(",folder="); lua_str(f.as_bytes(), &mut o) }
    o.push_str(",cc={");
    let lane_lua = |o: &mut String, lanes: &std::collections::BTreeMap<i64, Vec<Ev>>| {
        for (num, list) in lanes {
            let _ = write!(o, "[{num}]={{");
            for (k, e) in list {
                if e.reset { let _ = write!(o, "{{t={},v=0,shape=0,reset=true}},", e.t); }
                else { let _ = write!(o, "{{t={},v={},shape={},repeated={},trk={k},item={},index={}}},", e.t, e.v, e.shape, e.repeated, e.item, e.index); }
            }
            o.push_str("},");
        }
    };
    lane_lua(&mut o, &main);
    o.push_str("v2={");
    lane_lua(&mut o, &v2);
    o.push_str("}}");
    if let Some(d) = dyn_cc { let _ = write!(o, ",dyn_cc={d}"); }
    if let Some(ds) = &dynamics_staff {
        o.push_str(",dynamics_staff={");
        for (tick, part) in ds { let _ = write!(o, "[{tick}]="); part.lua(&mut o); o.push(','); }
        o.push('}');
    }
    if let Some(i) = hand_index { let _ = write!(o, ",hand_index={i}"); }
    if !pins.is_empty() {
        o.push_str(",pin_text={");
        for p in &pins { let _ = write!(o, "[{p}]=true,"); }
        o.push('}');
    }
    if !marks.is_empty() {
        o.push_str(",custom_marks={");
        for (_, m) in &marks {
            o.push_str("{ppq=");
            m.ppq.lua(&mut o);
            o.push_str(",pitch=");
            m.pitch.lua(&mut o);
            if let Some(e) = &m.effect { o.push_str(",effect="); lua_str(e, &mut o) }
            o.push_str(",text=");
            lua_str(&m.text, &mut o);
            if let Some(c) = &m.class { o.push_str(",class="); lua_str(c, &mut o) }
            let _ = write!(o, ",tick={}", m.tick);
            for (k, v) in [("effect_cc", m.effect_cc), ("effect_value", m.effect_value), ("upto", m.upto)] {
                if let Some(v) = v { let _ = write!(o, ",{k}={v}"); }
            }
            if let Some(keep) = &m.keep {
                o.push_str(",keep={");
                for k in keep { let _ = write!(o, "{k},"); }
                o.push('}');
            }
            o.push_str("},");
        }
        o.push('}');
    }
    o.push_str(&crate::cues::input_lua(h, t, &mut |c| r.keyswitches(c)));
    o.push('}');
    Ok(TrackInput { lua: o, last, default_clef, no_profile, diffs })
}

/// the reading as a Lua chunk: "return { input = {...}, last =, token = (the core's name for this
/// reading), default_clef =, no_profile =, diffs = { { trk =, cc =, t = }... }
/// }" (trk: 0 the track, else its hand's number), for the tests: the editor's reading stays in the core
pub fn input_lua(i: &TrackInput, token: u32) -> String {
    let mut o = format!("return {{input={},last={},token={token},default_clef=", i.lua, i.last);
    lua_str(i.default_clef.as_bytes(), &mut o);
    let _ = write!(o, ",no_profile={},diffs={{", i.no_profile);
    for (k, cc, t) in &i.diffs { let _ = write!(o, "{{trk={k},cc={cc},t={t}}},"); }
    o.push_str("}}");
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    /// what the markings write is what the lanes' codes says they are
    #[test]
    fn the_effects_and_dynamics_are_the_lanes_codes() {
        let file: serde_json::Value = serde_json::from_str(include_str!("../profiles/codes.json")).unwrap();
        let rules = file["rules"].as_object().unwrap();
        let (mut states, mut dynamics) = (0, 0);
        for (id, r) in rules {
            let (cc, value) = (r["cc"].as_i64(), r["value"].as_i64());
            match custom_effect(id) {
                Some((None, None, Some(name))) if name != "fp" => {
                    assert_eq!((cc, value), (Some(11), codes::dynamic_value(name)), "{id}");
                    dynamics += 1;
                }
                Some((Some(c), v, _)) => {
                    assert_eq!((cc, value), (Some(c), v), "{id}");
                    states += 1;
                }
                _ => {}
            }
        }
        assert!(states >= 19 && dynamics == 8, "{states} effects, {dynamics} dynamics compared");
    }

    #[test]
    fn custom_marks_read_as_the_lua_patterns_do() {
        let m = custom_marks(b"480|60|staccato|sempre%20stacc.|big;x|1|a|b;960.5|-1||hi|there|x;12|7|p|a|b c;");
        assert_eq!(m.len(), 3);
        assert_eq!(m[0].text, b"sempre stacc.");
        assert_eq!(m[0].effect.as_deref(), Some(&b"staccato"[..]));
        assert_eq!(m[0].class.as_deref(), Some(&b"big"[..]));
        assert_eq!(m[1].ppq, Num::F(960.5));
        assert!(m[1].effect.is_none());
        assert_eq!(m[1].text, b"hi|there|x", "no class: the rest is the label");
        assert_eq!(m[2].text, b"a|b c", "a class with a space isn't one");
    }

    #[test]
    fn a_hands_clef_from_its_name() {
        assert_eq!(hand_clef("Piano L.H.", &[]), "bass");
        assert_eq!(hand_clef("RH", &[]), "treble");
        assert_eq!(hand_clef("Lower", &[30, 40]), "bass");
    }
}
