//! Cue notes: another instrument's line written small in a part, over the bars before an entrance,
//! so the player finds their place. A cue is kept with the cueing instrument's track (KEY: "from:to:
//! guid,guid;", in QN, the cued instrument's tracks; ":1" or ":2" after them: only its upper or lower
//! voice), as its 8va lines are: notation only, never in the MIDI. Reading the track (input.rs) takes the cued notes from the cued tracks then, so a cue
//! follows its instrument's edits; the model writes them only in a part (model::Opts's cues), as a
//! voice of their own at cue size, stems up (its two voices: two, the lower one's stems down), the
//! instrument's abbreviation over the first note.
//! The bar menu makes one from the bars selected ("Cue from"), or takes them away.

use std::fmt::Write;

use score_host::{Clip, Host, Track};
use serde_json::{json, Value};

use crate::desk::Edits;
use crate::menus::Item;
use crate::parts;
use crate::profiles::{self, c_g, Value as Pv};
use crate::source::{self, Keyswitches};
use crate::theory::{self, TPQ};
use crate::track::{at, gmatch, run, tonumber};
use crate::writes::{Plan, Write1};

/// the track's key of its cues
pub const KEY: &str = "cues";
const EXT: &str = "ScoreEditor.";

/// a cue: from tick t1 to t2, of the instrument of these tracks (their GUIDs), its voices (0: both, 1: the
/// upper only, 2: the lower only)
#[derive(Clone, Debug, PartialEq)]
pub struct Cue { pub t1: i64, pub t2: i64, pub from: Vec<String>, pub voices: u8 }

fn ticks(qn: f64) -> i64 { (qn * TPQ as f64 + 0.5).floor() as i64 }
fn qn(tick: i64) -> f64 { tick as f64 / TPQ as f64 }

/// a track's cues, by start: "([%d%.]+):([%d%.]+):([^;:]+):?([12]?);" (one ending before it starts left out)
pub fn cues(h: &dyn Host, t: Track) -> Vec<Cue> {
    let v = h.track_get_bytes(t, &format!("{EXT}{KEY}")).unwrap_or_default();
    let num = |i: usize| run(&v, i, |c| c.is_ascii_digit() || c == b'.');
    let mut out: Vec<Cue> = gmatch(&v, |i| {
        let a = num(i)?;
        if !at(&v, a, b':') { return None }
        let b = num(a + 1)?;
        if !at(&v, b, b':') { return None }
        let e = run(&v, b + 1, |c| c != b';')?;
        if !at(&v, e, b';') { return None }
        let (t1, t2) = (ticks(tonumber(&v[i..a])?.f()), ticks(tonumber(&v[a + 1..b])?.f()));
        let rest = String::from_utf8_lossy(&v[b + 1..e]).into_owned();
        let (guids, voices) = match rest.rsplit_once(':') { Some((g, "1")) => (g, 1), Some((g, "2")) => (g, 2), _ => (rest.as_str(), 0) };
        let from = guids.split(',').filter(|g| !g.is_empty()).map(String::from).collect();
        Some((e + 1, Cue { t1, t2, from, voices }))
    }).into_iter().filter(|c| c.t2 > c.t1 && !c.from.is_empty()).collect();
    out.sort_by_key(|c| c.t1);
    out
}

/// what the track keeps once a cue of these tracks (none: no cue), of these voices, is put from t1 to t2: the
/// cues there cut out of the span
pub fn set(h: &dyn Host, t: Track, t1: i64, t2: i64, from: &[String], voices: u8) -> Plan {
    let mut list = Vec::new();
    for c in cues(h, t) {
        if c.t2 <= t1 || c.t1 >= t2 { list.push(c); continue }
        if c.t1 < t1 { list.push(Cue { t2: t1, ..c.clone() }) }
        if c.t2 > t2 { list.push(Cue { t1: t2, ..c }) }
    }
    if !from.is_empty() { list.push(Cue { t1, t2, from: from.to_vec(), voices }) }
    list.sort_by_key(|c| c.t1);
    let value: String = list.iter().map(|c| {
        let v = if c.voices > 0 { format!(":{}", c.voices) } else { String::new() };
        format!("{}:{}:{}{v};", c_g(qn(c.t1), 6), c_g(qn(c.t2), 6), c.from.join(","))
    }).collect();
    Plan { writes: vec![Write1 { trk: 0, item: None, key: KEY.into(), value: value.into_bytes() }], ret: None }
}

/// the tracks of these GUIDs that are there
pub fn tracks(h: &dyn Host, guids: &[String]) -> Vec<Track> {
    let all: Vec<Track> = (0..h.track_count().unwrap_or(0)).filter_map(|i| h.track_at(i)).collect();
    guids.iter().filter_map(|g| all.iter().copied().find(|&t| h.track_guid(t).as_deref() == Some(g))).collect()
}

/// the name a cue of these tracks is labelled with: their instrument's abbreviation (a keyboard written as
/// a folder of tracks: its folder's; as set in Instrument setup, else the usual one)
pub fn label(h: &dyn Host, from: &[Track]) -> String {
    let Some(&first) = from.first() else { return String::new() };
    let named = if from.len() > 1 { h.track_parent(first).unwrap_or(first) } else { first };
    let abbr = h.track_get_bytes(named, &format!("{EXT}abbr")).filter(|a| !a.is_empty());
    match abbr {
        Some(a) => String::from_utf8_lossy(&a).into_owned(),
        None => theory::abbreviation(String::from_utf8_lossy(&h.track_name_bytes(named).unwrap_or_default()).trim()),
    }
}

/// a track's cues as its input has them (",cues={...}"; none: no cue): each one's label, span and the
/// cued notes in it (grace notes and keyswitches left out, and the voice not cued), cut at its end, the
/// lower voice's marked as such when both are
pub fn input_lua(h: &dyn Host, t: Track, keyswitches: &mut dyn FnMut(Clip) -> Option<Keyswitches>) -> String {
    let list = cues(h, t);
    if list.is_empty() { return String::new() }
    let mut o = String::from(",cues={");
    for c in list {
        let from = tracks(h, &c.from);
        if from.is_empty() { continue }
        let _ = write!(o, "{{t1={},t2={},label=", c.t1, c.t2);
        profiles::lua(&Pv::Str(label(h, &from).into_bytes()), &mut o);
        o.push_str(",notes={");
        let mut notes: Vec<source::SNote> = from.iter().flat_map(|&f| source::track_notes(h, f, keyswitches))
            .filter(|n| n.grace.is_none() && n.s >= c.t1 && n.s < c.t2)
            .filter(|n| match c.voices { 1 => n.voice != Some(2), 2 => n.voice == Some(2), _ => true }).collect();
        notes.sort_by_key(|n| (n.s, n.p));
        for n in notes {
            let _ = write!(o, "{{s={},e={},p={}", n.s, n.e.min(c.t2), n.p);
            if c.voices == 0 && n.voice == Some(2) { o.push_str(",voice=2") }
            if let Some(sp) = n.spell { let _ = write!(o, ",spell={sp}"); }
            o.push_str("},");
        }
        o.push_str("}},");
    }
    o.push('}');
    o
}

/// the bar menu's items, in a part: a cue from each other instrument over bars m1 to m2 of staves s1 to s2
/// (1-based; an instrument written in two voices: both, or either), and the cues there taken away
pub fn items(h: &dyn Host, s1: usize, s2: usize, m1: i64, m2: i64) -> Vec<Item> {
    if parts::shown(h).is_empty() { return Vec::new() }
    let Ok(all) = parts::instruments(h) else { return Vec::new() };
    let facts = |from: &[i64], voices: u8| json!({ "s1": s1, "s2": s2, "m1": m1, "m2": m2, "from": from, "voices": voices });
    let two = |places: &[i64]| places.iter().filter_map(|&i| h.track_at(i32::try_from(i).ok()?))
        .any(|t| source::track_notes(h, t, &mut |_| None).iter().any(|n| n.voice == Some(2)));
    let mut sub: Vec<Item> = all.iter().filter(|(_, places)| !parts::is(h, places)).flat_map(|(name, places)| {
        let name = name.trim();
        let mut one = vec![Item::act(name, "cue", facts(places, 0))];
        if two(places) {
            one.push(Item::act(format!("{name} (upper voice)"), "cue", facts(places, 1)));
            one.push(Item::act(format!("{name} (lower voice)"), "cue", facts(places, 2)));
        }
        one
    }).collect();
    if sub.is_empty() { sub.push(Item::act("(no other instrument)", "cue", facts(&[], 0)).grayed(true)) }
    vec![Item::line(), Item::sub("Cue from", sub), Item::act("Remove cues from these bars", "cue", facts(&[], 0))]
}

impl Edits<'_> {
    /// a cue over bars m1 to m2 on each track of staves s1 to s2, of the instrument of the tracks "from" (by
    /// place; none: the cues there taken away)
    fn cue(&mut self, op: &Value) -> Result<bool, String> {
        let n = |k: &str| op.get(k).and_then(Value::as_i64).ok_or(format!("cue: no {k}"));
        let (s1, s2, m1, m2) = (n("s1")?.max(1) as usize, n("s2")?.max(1) as usize, n("m1")?, n("m2")?);
        let a = self.desk.act();
        let span = |m: i64| usize::try_from(m).ok().and_then(|m| a.lay.mticks.get(m).copied());
        let (Some(first), Some(last)) = (span(m1), span(m2)) else { return Ok(false) };
        let (t1, t2) = (first.0, last.0 + last.1);
        let places: Vec<i64> = op.get("from").and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
        let from: Vec<String> = places.iter().filter_map(|&i| a.h.track_guid(a.h.track_at(i as i32)?)).collect();
        if from.len() != places.len() { return Ok(false) }
        let voices = op.get("voices").and_then(Value::as_u64).filter(|&v| v <= 2).unwrap_or(0) as u8;
        let mut on: Vec<Track> = Vec::new();
        for si in s1..=s2 {
            if let Some(s) = self.staff(Some(si)) { if !on.contains(&s.track) { on.push(s.track) } }
        }
        if on.is_empty() { return Ok(false) }
        let h = self.desk.act().h;
        let name = if from.is_empty() { "remove cues".to_string() } else {
            format!("cue from {}{}", label(h, &tracks(h, &from)), ["", " (upper voice)", " (lower voice)"][voices as usize])
        };
        self.step(&name, |d| {
            for &t in &on {
                let mut a = d.desk.act();
                let plan = set(a.h, t, t1, t2, &from, voices);
                a.write_track(t, &plan);
            }
            Ok(true)
        })
    }

    /// these acts by their names (None: another's)
    pub(crate) fn cue_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        (act == "cue").then(|| self.cue(op))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{self, K};
    use crate::model::{self, InCue, InNote, Input, Measure};
    use score_host::Cc;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// two tracks, their data kept
    #[derive(Default)]
    struct Fake(RefCell<HashMap<(usize, String), Vec<u8>>>);
    impl Host for Fake {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn track_count(&self) -> Option<i32> { Some(2) }
        fn track_at(&self, i: i32) -> Option<Track> { (0..2).contains(&i).then(|| Track((i as usize + 1) as *mut _)) }
        fn track_guid(&self, t: Track) -> Option<String> { Some(format!("{{G{}}}", t.0 as usize)) }
        fn track_name(&self, t: Track) -> Option<String> { Some(if t.0 as usize == 1 { "Flute".into() } else { "Clarinet in B♭".into() }) }
        fn track_get(&self, t: Track, k: &str) -> Option<String> { self.track_get_bytes(t, k).map(|b| String::from_utf8_lossy(&b).into_owned()) }
        fn track_get_bytes(&self, t: Track, k: &str) -> Option<Vec<u8>> { self.0.borrow().get(&(t.0 as usize, k.to_string())).cloned() }
        fn track_set(&self, t: Track, k: &str, v: &str) -> bool { self.0.borrow_mut().insert((t.0 as usize, k.into()), v.as_bytes().to_vec()); true }
    }
    fn put(f: &Fake, t: Track, p: Plan) { for w in p.writes { f.track_set(t, &format!("{EXT}{}", w.key), &String::from_utf8_lossy(&w.value)); } }
    const BAR: i64 = 4 * TPQ;

    #[test]
    fn kept_with_the_track_and_taken_away() {
        let f = Fake::default();
        let (fl, cl) = (f.track_at(0).unwrap(), f.track_at(1).unwrap());
        put(&f, cl, set(&f, cl, 2 * BAR, 4 * BAR, &["{G1}".into()], 0));
        assert_eq!(f.track_get(cl, "ScoreEditor.cues").as_deref(), Some("8:16:{G1};"));
        assert_eq!(cues(&f, cl), [Cue { t1: 2 * BAR, t2: 4 * BAR, from: vec!["{G1}".into()], voices: 0 }]);
        assert_eq!(tracks(&f, &cues(&f, cl)[0].from), [fl]);
        assert_eq!(label(&f, &[fl]), "Fl.");
        // (one over it: the old one cut where they meet)
        put(&f, cl, set(&f, cl, 3 * BAR, 5 * BAR, &["{G1}".into(), "{G9}".into()], 0));
        assert_eq!(f.track_get(cl, "ScoreEditor.cues").as_deref(), Some("8:12:{G1};12:20:{G1},{G9};"));
        assert_eq!(tracks(&f, &cues(&f, cl)[1].from), [fl], "a track that's gone left out");
        // (taken away from a bar in the middle: what's around it kept)
        put(&f, cl, set(&f, cl, 3 * BAR, 4 * BAR, &[], 0));
        let left: Vec<(i64, i64)> = cues(&f, cl).iter().map(|c| (c.t1 / BAR, c.t2 / BAR)).collect();
        assert_eq!(left, [(2, 3), (4, 5)]);
        put(&f, cl, set(&f, cl, 0, 8 * BAR, &[], 0));
        assert!(cues(&f, cl).is_empty());
        // (what can't be read: left out)
        f.track_set(cl, "ScoreEditor.cues", "x:1:{G1};4:2:{G1};8:12:;8:12:{G1};");
        assert_eq!(cues(&f, cl).len(), 1);
        // (only one of its voices: kept with it; the one there before, of both, replaced)
        put(&f, cl, set(&f, cl, 2 * BAR, 3 * BAR, &["{G1}".into()], 2));
        put(&f, cl, set(&f, cl, 4 * BAR, 5 * BAR, &["{G1}".into()], 1));
        put(&f, cl, set(&f, cl, 3 * BAR, 4 * BAR, &["{G1}".into()], 0));
        assert_eq!(f.track_get(cl, "ScoreEditor.cues").as_deref(), Some("8:12:{G1}:2;12:16:{G1};16:20:{G1}:1;"));
        assert_eq!(cues(&f, cl).iter().map(|c| c.voices).collect::<Vec<_>>(), [2, 0, 1]);
        assert_eq!(cues(&f, cl)[0].from, ["{G1}"]);
    }

    /// a part's staff: its own rest in bars 1 and 2, its entrance in bar 3; a cue of the flute's over bars 1 and 2
    fn staff(cued: bool) -> (Vec<Measure>, Vec<model::Staff>) {
        let measures: Vec<Measure> = (0..3).map(|i| Measure { start: i * BAR, len: BAR, num: 4, den: 4 }).collect();
        let own = vec![InNote { s: 2 * BAR, e: 3 * BAR, p: 62, ..Default::default() }];
        let flute = (0..6).map(|k| InNote { s: BAR + k * TPQ / 2, e: BAR + (k + 1) * TPQ / 2, p: 72 + k, ..Default::default() }).collect();
        let cue = InCue { t1: 0, t2: 2 * BAR, label: "Fl.".into(), notes: flute };
        let input = Input { name: "Oboe".into(), key: Some(0), notes: own, cues: vec![cue], ..Default::default() };
        let staves = model::build(&[input], &measures, &model::Opts { cues: cued, ..Default::default() });
        (measures, staves)
    }

    /// the flute as two voices in bar 1 (eighths over a held C, its voice 2), the oboe resting there; in bar 2 the
    /// oboe's own note under the flute's two voices
    fn two_voices(scale: f64) -> (Vec<Measure>, Vec<model::Staff>) {
        let measures: Vec<Measure> = (0..3).map(|i| Measure { start: i * BAR, len: BAR, num: 4, den: 4 }).collect();
        let own = vec![InNote { s: BAR, e: 2 * BAR, p: 62, ..Default::default() }];
        let mut flute: Vec<InNote> = Vec::new();
        for bar in [0, BAR] {
            flute.extend((0..8).map(|k| InNote { s: bar + k * TPQ / 2, e: bar + (k + 1) * TPQ / 2, p: 64 + k, ..Default::default() }));
            flute.extend([0, 2].map(|h| InNote { s: bar + h * TPQ, e: bar + (h + 2) * TPQ, p: 60, voice: Some(2), ..Default::default() }));
        }
        let cue = InCue { t1: 0, t2: 2 * BAR, label: "Fl. 1".into(), notes: flute };
        let input = Input { name: "Oboe".into(), key: Some(0), notes: own, cues: vec![cue], ..Default::default() };
        let staves = model::build(&[input], &measures, &model::Opts { cues: true, cue_scale: Some(scale), ..Default::default() });
        (measures, staves)
    }

    #[test]
    fn two_voices_as_the_instrument_writes_them() {
        let (measures, mut st) = two_voices(0.5);
        let bar = &st[0].measures[0];
        let cue = |v: i64| -> Vec<&model::Event> { bar.events.iter().filter(|e| e.cue && e.chord && e.voice == Some(v)).collect() };
        assert_eq!(cue(3).len(), 8, "the upper voice's eighths");
        assert!(cue(3).iter().all(|e| e.stem == Some("up") && e.notes.len() == 1), "stems up, the held C not in them");
        assert_eq!(cue(4).iter().map(|e| e.dur).collect::<Vec<_>>(), [2 * TPQ, 2 * TPQ], "the held C two half notes, not eighths");
        assert!(cue(4).iter().all(|e| e.stem == Some("down")), "its stems down");
        let rest = bar.events.iter().find(|e| !e.cue).expect("the oboe's rest");
        assert_eq!(rest.clear_below, Some(-2 - 4), "the oboe's rest clear of the low C's stems (two steps, at half size)");
        let labels: Vec<_> = st[0].measures.iter().flat_map(|b| &b.events).filter_map(|e| e.cue_label.as_deref()).collect();
        assert_eq!(labels, ["Fl. 1"]);
        // (the oboe playing in bar 2: only the upper voice cued there)
        let b2 = &st[0].measures[1];
        assert!(b2.events.iter().any(|e| e.cue && e.voice == Some(3)) && !b2.events.iter().any(|e| e.voice == Some(4)), "one cue voice by the oboe's own");
        // (drawn: the rest under the lower voice's stems)
        let lay = layout::layout(&mut st, &measures, &layout::Opts { cue_scale: Some(0.5), ..Default::default() }, None);
        let m0 = &lay.measures[0];
        let inside = |x: f64| x > m0.x && x < m0.x + m0.w;
        let down = lay.prims.iter().filter(|p| p.k == K::Rect && p.w == layout::STEM && inside(p.x)).map(|p| p.y + p.h).fold(f64::MIN, f64::max);
        let rest = lay.prims.iter().find(|p| p.k == K::Glyph && p.g.starts_with("rest") && inside(p.x)).expect("drawn");
        assert!(rest.y > down, "the rest at {} below the stems' ends at {down}", rest.y);
        // (a bigger cue: its rest further down)
        let (_, big) = two_voices(1.0);
        assert!(big[0].measures[0].events.iter().find(|e| !e.cue).unwrap().clear_below < Some(-6));
    }

    #[test]
    fn a_voice_of_their_own_in_a_part_only() {
        let (_, st) = staff(true);
        let bars = &st[0].measures;
        assert!(bars[0].events.iter().all(|e| !e.cue), "no cue in a bar where its instrument has no note");
        let cue: Vec<&model::Event> = bars[1].events.iter().filter(|e| e.cue).collect();
        assert_eq!(cue.iter().filter(|e| e.chord).map(|e| e.notes.len()).sum::<usize>(), 6);
        assert!(cue.iter().all(|e| e.voice == Some(3) && (e.chord && e.stem == Some("up") || !e.chord && e.hidden)), "stems up, its rests not drawn");
        let labels: Vec<_> = bars.iter().flat_map(|b| &b.events).filter_map(|e| e.cue_label.as_deref()).collect();
        assert_eq!(labels, ["Fl."], "the label over its first note");
        let own: Vec<&model::Event> = bars[1].events.iter().filter(|e| !e.cue).collect();
        assert!(own.iter().all(|e| !e.chord && e.rest_pos == Some(0)), "the staff's own rest below it");
        assert!(bars[2].events.iter().all(|e| !e.cue));
        let (_, score) = staff(false);
        assert!(score[0].measures.iter().flat_map(|b| &b.events).all(|e| !e.cue), "not in the score");
    }

    #[test]
    fn drawn_small_not_picked_and_not_a_rest() {
        let (measures, mut st) = staff(true);
        let lay = layout::layout(&mut st, &measures, &layout::Opts { multirest: true, ..Default::default() }, None);
        let heads: Vec<&layout::Prim> = lay.prims.iter().filter(|p| p.k == K::Glyph && p.g.starts_with("notehead")).collect();
        assert_eq!(heads.len(), 7);
        assert_eq!(heads.iter().filter(|p| p.scale == Some(layout::CUE_SCALE)).count(), 6, "the cue's heads small");
        assert_eq!(lay.hits.len(), 1, "only the staff's own note can be picked");
        assert!(lay.prims.iter().any(|p| p.k == K::Text && p.s == "Fl."), "labelled");
        assert!(lay.measures.iter().all(|m| !m.folded), "its bar not folded into a multi-bar rest");
        // (its stems end inside its beams, which are thicker than they are; at Page setup's size too)
        for k in [layout::CUE_SCALE, 0.2, 0.6, 1.0] {
            let (measures, mut st) = staff(true);
            let lay = layout::layout(&mut st, &measures, &layout::Opts { cue_scale: Some(k), ..Default::default() }, None);
            let bar = &lay.measures[1];
            let inside = |x: f64| x > bar.x + 0.5 && x < bar.x + bar.w - 0.5;
            let beams: Vec<&layout::Prim> = lay.prims.iter().filter(|p| p.k == K::Poly && inside(p.pts[0])).collect();
            let stems: Vec<&layout::Prim> = lay.prims.iter().filter(|p| p.k == K::Rect && p.w == layout::STEM && inside(p.x)).collect();
            assert_eq!((beams.len(), stems.len()), (3, 6), "at {k}: three beamed pairs");
            for b in &beams { assert!(b.pts[7] - b.pts[1] > layout::STEM, "at {k}: a beam {} thick", b.pts[7] - b.pts[1]) }
            for sm in &stems {
                let b = beams.iter().find(|b| sm.x >= b.pts[0] - 1e-9 && sm.x <= b.pts[2] + 1e-9).expect("its beam");
                let top = b.pts[1] + (b.pts[3] - b.pts[1]) * (sm.x - b.pts[0]) / (b.pts[2] - b.pts[0]);
                assert!(sm.y > top && sm.y < top + b.pts[7] - b.pts[1], "at {k}: a stem from {} to its beam from {top}", sm.y);
            }
            let heads = lay.prims.iter().filter(|p| p.k == K::Glyph && p.g.starts_with("notehead") && p.scale == Some(k)).count();
            assert_eq!(heads, 6, "at {k}: its heads that size");
        }
        let (_, mut score) = staff(false);
        let lay = layout::layout(&mut score, &measures, &layout::Opts { multirest: true, ..Default::default() }, None);
        assert!(lay.measures[1].folded, "without the cue: bars 1 and 2 one rest");
    }
}
