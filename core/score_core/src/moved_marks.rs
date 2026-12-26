//! What's kept by its place in time, moved with bars added or removed (moved_bars.rs): a track's clef changes, 8va
//! lines, lyrics, slurs reshaped and flipped, markings moved by hand, hairpins written as text, the staff its
//! dynamics are on and its cues (as its 8va lines); the project's tempo texts, their beats and a recorded rubato's old markers. An item's take
//! keeps its own by its MIDI's ticks, which go where the item goes: only an 8va line going on past the place
//! changes there, and what a cut leaves before an item's start.
//!
//! The DAW's undo can have back a track, a take or the project's data without the others, so each says at
//! which bars it is (STAMP: a Move's id), and only one that isn't there yet is moved.

use std::collections::{HashMap, HashSet};

use score_host::{Clip, Host, Track};

use crate::actions::Act;
use crate::clipboard::{hidden_key, offset_key, tostring};
use crate::moved_bars::{near, Change, Move, NEAR};
use crate::profiles::c_g;
use crate::project::{self, c_f, text, Writes};
use crate::theory::TPQ;
use crate::track::{tonumber, Num};
use crate::undo::Undo;

const STAMP: &str = "bar_places";
const TEMPO_STAMP: &str = "tempo_places";
const EXT: &str = "ScoreEditor.";
const CLEFS: [&str; 3] = ["clefs", "clefs_upper", "clefs_lower"];
const LINES: [&str; 3] = ["ottava", "ottava_upper", "ottava_lower"];
/// (entries by their place in quarter notes, and what's between them)
const BY_QN: [(&str, u8); 9] = [("lyrics", b'\n'), ("slurs", b';'), ("slurs_upper", b';'), ("slurs_lower", b';'),
    ("slurs_flip", b' '), ("slurs_upper_flip", b' '), ("slurs_lower_flip", b' '), ("pins_text", b' '), ("tempo_beats", b';')];
const OFFSETS: [&str; 3] = ["marks_dy", "marks_dy_upper", "marks_dy_lower"];
const DYNAMICS: &str = "dynamics_staff";

fn ticks(q: f64) -> i64 { (q * TPQ as f64 + 0.5).floor() as i64 }
fn qn(t: f64) -> f64 { t / TPQ as f64 }
fn number(b: &[u8]) -> Option<f64> { tonumber(b).map(Num::f).filter(|x| x.is_finite()) }
/// each entry of a text (its separator after it) as f makes it, None: gone; one f can't read is given back as it is
fn each(text: &[u8], sep: u8, f: impl Fn(&[u8]) -> Option<Vec<u8>>) -> Vec<u8> {
    let list: Vec<Vec<u8>> = text.split(|&c| c == sep).filter(|e| !e.is_empty()).filter_map(f).collect();
    let mut out = list.join(&[sep][..]);
    if !out.is_empty() && text.last() == Some(&sep) { out.push(sep) }
    out
}
/// an entry's first number (up to one of `ends`) and the rest
fn head(e: &[u8]) -> Option<(f64, &[u8])> {
    let n = e.iter().take_while(|c| c.is_ascii_digit() || matches!(c, b'.' | b'-')).count();
    Some((number(&e[..n])?, &e[n..]))
}
/// entries by quarter note ("%.<p>g", as their writers have it)
fn by_qn(text: &[u8], sep: u8, p: i32, c: &Change) -> Vec<u8> {
    each(text, sep, |e| {
        let Some((q, rest)) = head(e) else { return Some(e.to_vec()) };
        let to = c.place(q)?;
        Some(if near(to, q) { e.to_vec() } else { [c_g(to, p).as_bytes(), rest].concat() })
    })
}
/// a place in ticks
fn tick(t: f64, c: &Change) -> Option<i64> { c.place(qn(t)).map(ticks) }

/// the project's hidden markings, each by its tick
pub(crate) fn hidden(h: &dyn Host, c: &Change) -> Vec<u8> {
    let list: Vec<Vec<u8>> = project::hidden_marks(h).into_iter().filter_map(|k| {
        let Some((kind, name, t, who)) = hidden_key(&k) else { return Some(k) };
        Some([&kind[..], &name, tick(t.f(), c)?.to_string().as_bytes(), &who].join(&b'|'))
    }).collect();
    project::set_hidden_marks(list).remove(0).1
}

/// a track's 8va lines ("from:to:dir;"): one the bars removed had the start of goes on after them
fn lines(text: &[u8], c: &Change) -> Vec<u8> {
    each(text, b';', |e| {
        let f: Vec<&[u8]> = e.split(|&c| c == b':').collect();
        let (Some(a), Some(b), 3..=4) = (f.first().and_then(|x| number(x)), f.get(1).and_then(|x| number(x)), f.len()) else { return Some(e.to_vec()) };
        let (a, b) = (c.place(a).unwrap_or(c.q), c.end(b));
        (b > a + NEAR).then(|| [c_g(a, 6).as_bytes(), c_g(b, 6).as_bytes()].into_iter().chain(f[2..].iter().copied()).collect::<Vec<_>>().join(&b':'))
    })
}
/// a track's clef changes ("at:clef;..."): the last one the bars removed had is the one after them
fn clefs(text: &[u8], c: &Change) -> Vec<u8> {
    let list: Vec<(f64, &[u8])> = text.split(|&c| c == b';').filter_map(head).collect();
    let mut out: Vec<(f64, &[u8])> = list.iter().filter_map(|&(q, clef)| Some((c.place(q)?, clef))).collect();
    let gone = list.iter().filter(|e| c.place(e.0).is_none()).max_by(|a, b| a.0.total_cmp(&b.0));
    if let Some(g) = gone.filter(|_| !out.iter().any(|e| near(e.0, c.q))) { out.push((c.q, g.1)) }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.iter().map(|(q, clef)| [c_g(*q, 6).as_bytes(), clef].concat()).collect::<Vec<_>>().join(&b';')
}

/// a track's data (key past "ScoreEditor.") with the bars moved
fn track_value(key: &str, v: &[u8], c: &Change) -> Vec<u8> {
    if CLEFS.contains(&key) { return clefs(v, c) }
    if LINES.contains(&key) || key == crate::cues::KEY { return lines(v, c) }
    if let Some(&(_, sep)) = BY_QN.iter().find(|k| k.0 == key) { return by_qn(v, sep, if key == "pins_text" { 10 } else { 6 }, c) }
    if key == DYNAMICS {
        return each(v, b';', |e| { let Some((t, rest)) = head(e) else { return Some(e.to_vec()) }; Some([tick(t, c)?.to_string().as_bytes(), rest].concat()) })
    }
    // (a marking moved by hand: "kind:tick:name=spaces;", its kind and name escaped)
    each(v, b';', |e| {
        let Some((k, t, name)) = offset_key(e) else { return Some(e.to_vec()) };
        Some([&k[..], &tostring(Num::I(tick(t.f(), c)?)), &name].join(&b':'))
    })
}
fn track_keys() -> impl Iterator<Item = &'static str> {
    CLEFS.into_iter().chain(LINES).chain(BY_QN.into_iter().map(|k| k.0).filter(|k| *k != "tempo_beats")).chain(OFFSETS).chain([DYNAMICS, crate::cues::KEY])
}

/// the project's tempo texts, the beats their markings count and a recorded rubato's old markers. One that
/// belongs to a tempo marker still where it was (the items alone were moved) stays with it
fn tempo(h: &dyn Host, c: &Change) -> Writes {
    let markers: Vec<f64> = h.tempo_markers().unwrap_or_default().into_iter().filter_map(|(t, _)| h.time_qn(t)).collect();
    let is = |q: f64| markers.iter().any(|&m| near(m, q));
    let to = |q: f64| match c.place(q) { Some(p) if is(q) && !is(p) => Some(q), None if is(q) && !is(c.q) => Some(q), p => p };
    let mut out = Writes::new();
    let texts = text(h, "tempo_text");
    out.push(("tempo_text".into(), each(&texts, b';', |e| {
        let f: Vec<&[u8]> = e.split(|&c| c == b':').collect();
        let (Some(a), Some(b), 4) = (f.get(1).and_then(|x| number(x)), f.get(2).and_then(|x| number(x)), f.len()) else { return Some(e.to_vec()) };
        let at = to(a)?;
        let end = if near(at, a) && !near(c.place(a).unwrap_or(f64::MAX), a) { b } else { c.end(b).max(at) };
        Some([f[0], c_f(at, 6).as_bytes(), c_f(end, 6).as_bytes(), f[3]].join(&b':'))
    })));
    out.push(("tempo_beats".into(), each(&text(h, "tempo_beats"), b';', |e| {
        let Some((q, rest)) = head(e) else { return Some(e.to_vec()) };
        Some([c_f(to(q)?, 6).as_bytes(), rest].concat())
    })));
    let mut olds = Writes::new();
    for (key, v) in rubatos(h) {
        let q = number(key["rubato_old_".len()..].as_bytes()).unwrap_or(0.0);
        let Some(at) = to(q) else { olds.push((key, Vec::new())); continue };
        if near(at, q) { olds.push((key, v)); continue }
        if !olds.iter().any(|k| k.0 == key) { olds.push((key, Vec::new())) }
        let v = each(&v, b';', |e| { let Some((x, rest)) = head(e) else { return Some(e.to_vec()) }; Some([c_f(x + at - q, 6).as_bytes(), rest].concat()) });
        let new = format!("rubato_old_{}", c_f(at, 4));
        olds.retain(|k| k.0 != new);
        olds.push((new, v));
    }
    out.extend(olds);
    out
}
/// the old markers of the rubatos recorded: by their key
fn rubatos(h: &dyn Host) -> Writes {
    let mut out = Writes::new();
    for t in project::tempo_text(h) {
        let Some(q) = t.q1.filter(|_| t.kind == b"recorded") else { continue };
        let key = format!("rubato_old_{}", c_f(q.f(), 4));
        let v = text(h, &key);
        if !v.is_empty() && !out.iter().any(|k| k.0 == key) { out.push((key, v)) }
    }
    out
}

/// a take's 8va lines and clef changes, the item where it is now: a line starting in an item before the place
/// goes on over what was put in after it (or less far); what a cut left before the start of the item right
/// after the bars removed is at its start
fn take(h: &dyn Host, clip: Clip, c: &Change) -> Writes {
    let Some((s, e)) = h.clip_span(clip) else { return Writes::new() };
    let (first, last) = (s < c.q - NEAR, c.d < 0.0 && near(s, c.q));
    if !first && !last { return Writes::new() }
    let at = |x: &[u8]| number(x).and_then(|p| h.clip_qn(clip, p));
    let put = |q: f64| c_g(h.clip_ppq(clip, q).unwrap_or(0.0), 10).into_bytes();
    let get = |k: &str| h.clip_get_bytes(clip, &format!("{EXT}{k}")).unwrap_or_default();
    let mut out = Writes::new();
    for k in LINES {
        out.push((k.into(), each(&get(k), b';', |x| {
            let f: Vec<&[u8]> = x.split(|&c| c == b':').collect();
            let (Some(a), Some(b), 3) = (f.first().and_then(|x| at(x)), f.get(1).and_then(|x| at(x)), f.len()) else { return Some(x.to_vec()) };
            if first && a < e.min(c.q) - NEAR && b > c.q + NEAR { return Some([f[0], &put(c.end(b)), f[2]].join(&b':')) }
            // (one of the bars before's, whose own item has it: not one of the bars removed)
            if last && a >= s + c.d - NEAR && a < s - NEAR && b > s + NEAR { return Some([&put(s)[..], f[1], f[2]].join(&b':')) }
            Some(x.to_vec())
        })));
    }
    if last {
        for k in CLEFS {
            let v = get(k);
            let list: Vec<(f64, &[u8])> = v.split(|&c| c == b';').filter_map(|x| { let (p, clef) = head(x)?; Some((h.clip_qn(clip, p)?, clef)) }).collect();
            if list.iter().any(|x| near(x.0, s)) { continue }
            let Some(x) = list.iter().filter(|x| x.0 >= s + c.d - NEAR && x.0 < s - NEAR).max_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
            out.push((k.into(), [&v[..], &put(s), x.1, b";"].concat()));
        }
    }
    out
}

/// whose data it is
#[derive(Clone, Copy)]
enum On { Tempo, Track(Track), Take(Clip) }
impl On {
    fn id(self, h: &dyn Host) -> String {
        match self { On::Tempo => String::new(), On::Track(t) => h.track_guid(t).unwrap_or_default(), On::Take(c) => format!("take {}", h.clip_id(c).unwrap_or_default()) }
    }
    fn get(self, h: &dyn Host, key: &str) -> Vec<u8> {
        match self {
            On::Tempo => text(h, key),
            On::Track(t) => h.track_get_bytes(t, &format!("{EXT}{key}")).unwrap_or_default(),
            On::Take(c) => h.clip_get_bytes(c, &format!("{EXT}{key}")).unwrap_or_default(),
        }
    }
    /// what it keeps by place (those it has)
    fn kept(self, h: &dyn Host) -> Writes {
        let all: Writes = match self {
            On::Tempo => ["tempo_text", "tempo_beats"].map(|k| (k.to_string(), text(h, k))).into_iter().chain(rubatos(h)).collect(),
            On::Track(_) => track_keys().map(|k| (k.to_string(), self.get(h, k))).collect(),
            On::Take(_) => LINES.into_iter().chain(CLEFS).map(|k| (k.to_string(), self.get(h, k))).collect(),
        };
        all.into_iter().filter(|e| !e.1.is_empty()).collect()
    }
    fn moved(self, h: &dyn Host, c: &Change) -> Writes {
        match self {
            On::Tempo => tempo(h, c),
            On::Track(_) => self.kept(h).into_iter().map(|(k, v)| { let v = track_value(&k, &v, c); (k, v) }).collect(),
            On::Take(t) => take(h, t, c),
        }
    }
    /// written (quiet: no undo step made or opened for it)
    fn set(self, h: &dyn Host, undo: &mut Undo, key: &str, v: &[u8], quiet: bool) {
        match self {
            On::Tempo => { undo.set_project(h, crate::editor::SECTION, key, v); }
            On::Track(t) => { undo.set_track(h, t, key, v, quiet); }
            On::Take(c) => {
                let before = h.change_count();
                h.clip_set_bytes(c, &format!("{EXT}{key}"), v);
                undo.reads.mark(h, c.0, before);
            }
        }
    }
    fn stamp(self) -> &'static str { if let On::Tempo = self { TEMPO_STAMP } else { STAMP } }
}

fn tracks(h: &dyn Host) -> Vec<Track> { (0..h.track_count().unwrap_or(0)).filter_map(|i| h.track_at(i)).collect() }

/// whether anything is kept by its place outside what the project keeps by bar
pub(crate) fn any(h: &dyn Host) -> bool {
    ["tempo_text", "tempo_beats"].iter().any(|k| !text(h, k).is_empty()) || tracks(h).into_iter().any(|t| track_keys().any(|k| !On::Track(t).get(h, k).is_empty())
        || h.track_items(t).into_iter().any(|(_, c)| LINES.iter().chain(&CLEFS).any(|k| !On::Take(c).get(h, k).is_empty())))
}

/// the tracks', the takes' and the tempo's data moved from the bars the move was made from to those it made (on), or
/// back; those there already left; whether any changed
pub(crate) fn follow(a: &mut Act, m: &mut Move, on: bool, quiet: bool) -> bool {
    let h = a.h;
    let (from, to) = if on { (&m.ids[0], &m.ids[1]) } else { (&m.ids[1], &m.ids[0]) };
    let c = if on { m.change } else { m.change.back() };
    let mut list = vec![On::Tempo];
    for t in tracks(h) {
        list.push(On::Track(t));
        list.extend(h.track_items(t).into_iter().map(|(_, c)| On::Take(c)));
    }
    let mut any = false;
    for x in list {
        let at = x.get(h, x.stamp());
        // (back: only what is known to have been moved: the DAW's undo has the rest back as it was)
        if if on { at == to.as_bytes() } else { at != from.as_bytes() } { continue }
        let (id, now) = (x.id(h), x.kept(h));
        let known = m.marks.get(&id).filter(|k| k[!on as usize] == now).map(|k| k[on as usize].clone());
        if now.is_empty() && known.is_none() && at.is_empty() { continue }
        // (a take's, worked out: only what changes)
        let whole = known.is_some() || !matches!(x, On::Take(_));
        let mut new = known.unwrap_or_else(|| x.moved(h, &c));
        let named: HashSet<String> = new.iter().map(|e| e.0.clone()).collect();
        if whole { new.extend(now.iter().filter(|e| !named.contains(&e.0)).map(|e| (e.0.clone(), Vec::new()))) }
        new.retain(|(k, v)| x.get(h, k) != *v);
        if new.is_empty() && matches!(x, On::Take(_)) && at.is_empty() { continue }
        for (k, v) in &new { x.set(h, a.undo, k, v, quiet) }
        x.set(h, a.undo, x.stamp(), to.as_bytes(), quiet);
        any |= !new.is_empty();
        if on && !new.is_empty() { m.marks.insert(id, [now, x.kept(h)]); }
    }
    any
}
/// what tracks, takes and tempo kept before a move and after it
pub(crate) type Marks = HashMap<String, [Writes; 2]>;

#[cfg(test)]
mod tests {
    use super::*;

    /// two bars of 4/4 put in at 16, or 16 to 24 taken out
    const IN: Change = Change { q: 16.0, d: 8.0, from: 4, by: 2, last: 12 };
    const OUT: Change = Change { q: 16.0, d: -8.0, from: 6, by: -2, last: 12 };
    fn moved(k: &str, v: &str, c: &Change) -> String { String::from_utf8(track_value(k, v.as_bytes(), c)).unwrap() }

    #[test]
    fn a_tracks_own_put_in() {
        assert_eq!(moved("clefs", "4:bass;16:treble;20.5:alto", &IN), "4:bass;24:treble;28.5:alto");
        assert_eq!(moved("ottava", "8:16:1;12:20:-1;16:18:1;", &IN), "8:16:1;12:28:-1;24:26:1;", "one ending there stays, one through it goes on over the new bars");
        assert_eq!(moved("cues", "8:16:{G1};12:20:{G1},{G2};", &IN), "8:16:{G1};12:28:{G1},{G2};", "a cue as an 8va line");
        assert_eq!(moved("cues", "12:20:{G1}:2;", &IN), "12:28:{G1}:2;", "...with its voice");
        assert_eq!(moved("lyrics", "15\t-\tla; 16\n16\t_2\tlu\n", &IN), "15\t-\tla; 16\n24\t_2\tlu\n");
        assert_eq!(moved("slurs", "4:0,0,0,0,1.5,0,0,0;17:1,0,0,0,0,0,0,0", &IN), "4:0,0,0,0,1.5,0,0,0;25:1,0,0,0,0,0,0,0");
        assert_eq!((moved("slurs_flip", "4 17", &IN), moved("pins_text", "4 15.99895833", &IN)), ("4 25".into(), "4 23.99895833".into()), "a hairpin a tick before its note");
        assert_eq!(moved("marks_dy", "dyn:15360:p=-1.5;text:3840:a%3Bb:c=2;", &IN), "dyn:23040:p=-1.5;text:3840:a%3Bb:c=2;");
        assert_eq!(moved("dynamics_staff", "3840;15360:2;", &IN), "3840;23040:2;");
        assert_eq!(moved("lyrics", "odd\n", &IN), "odd\n", "what can't be read: as it is");
    }

    #[test]
    fn a_tracks_own_taken_out() {
        assert_eq!(moved("clefs", "4:bass;17:treble;20:alto;30:bass", &OUT), "4:bass;16:alto;22:bass", "the last clef there is the one after it");
        assert_eq!(moved("clefs", "17:treble;24:bass", &OUT), "16:bass");
        assert_eq!(moved("ottava", "8:18:1;17:20:1;20:30:-1;26:28:1;", &OUT), "8:16:1;16:22:-1;18:20:1;");
        assert_eq!(moved("cues", "17:20:{G1};20:30:{G1};", &OUT), "16:22:{G1};", "one in the bars taken out: gone");
        assert_eq!((moved("lyrics", "17\t\tla\n24\t\tlu\n", &OUT), moved("slurs_flip", "17", &OUT)), ("16\t\tlu\n".into(), String::new()));
        assert_eq!(moved("marks_dy", "dyn:16320:p=1;", &OUT), "");
    }

    #[test]
    fn there_and_back() {
        assert_eq!((IN.back(), OUT.back().back()), (Change { q: 16.0, d: -8.0, from: 6, by: -2, last: 14 }, OUT));
        for (k, v) in [("clefs", "4:bass;16:treble"), ("ottava", "8:16:1;12:20:-1;"), ("lyrics", "15\t\tla\n16\t\tlu\n"), ("marks_dy", "dyn:15360:p=1;")] {
            assert_eq!(moved(k, &moved(k, v, &IN), &IN.back()), v);
        }
    }
}
