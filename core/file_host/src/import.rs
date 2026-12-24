//! A MIDI file made a project, and a project made a MIDI file. In: a track of the file is a track with
//! one item from the start to the end of the last bar with music in any; a file of one track (format 0)
//! is parted by channel. What the file has that the score has no use for (markers, copyright, sysex...)
//! is kept and written again. Out: what sounds (muted notes and items left out), a gradual tempo or a
//! CC's curve in steps, as a MIDI file has neither; the project whole is state.rs's.

use std::rc::Rc;

use crate::smf::{Event, Smf};
use crate::song::{Item, Midi, Song, Track, TPQ};
use crate::tempo::{Map, Marker};
use crate::Ids;

/// the longest file taken, in ticks here (about 250,000 bars)
const LONGEST: i64 = 960 * 1_000_000;

/// a tempo as it was likely typed: the fewest decimals that give these microseconds a quarter
fn bpm(us: u32) -> f64 {
    let exact = 60e6 / us as f64;
    [1.0, 10.0, 100.0, 1000.0].iter().map(|k| (exact * k).round() / k).find(|b| *b > 0.0 && (60e6 / b).round() == us as f64).unwrap_or(exact)
}
fn us(bpm: f64) -> u32 { (60e6 / bpm).round().clamp(1.0, 0xFF_FFFF as f64) as u32 }

/// events (their ticks as here) as an item's MIDI
fn midi(evs: &[(i64, &[u8])], end: i64) -> Option<Midi> {
    let (mut raw, mut last) = (Vec::new(), 0);
    for (t, msg) in evs.iter().copied().chain([(end, &[0xB0u8, 123, 0][..])]) {
        raw.extend(((t - last) as i32).to_le_bytes());
        raw.push(0);
        raw.extend((msg.len() as u32).to_le_bytes());
        raw.extend(msg);
        last = t;
    }
    Midi::from_raw(&raw)
}

/// what's read of a file: the project, what of it is no track's (written again as it was), whether its
/// ticks aren't all whole ones here (its notes then moved by less than a 1/1900 of a quarter note)
pub struct Read { pub song: Song, pub extra: Vec<Event>, pub rounded: bool }

pub fn song(f: &Smf, ids: &mut Ids) -> Result<Read, String> {
    let div = f.div as i64;
    let mut rounded = false;
    let mut tick = |t: i64| { rounded |= t * 960 % div != 0; (t * 1920 + div) / (2 * div) };
    let mut tracks: Vec<(Vec<u8>, Vec<(i64, &[u8])>)> = Vec::new();
    let (mut extra, mut tempos, mut sigs) = (Vec::new(), Vec::new(), Vec::new());
    for (k, t) in f.tracks.iter().enumerate() {
        let (mut name, mut evs) = (Vec::new(), Vec::new());
        for e in t {
            let at = tick(e.tick);
            if at > LONGEST { return Err("this MIDI file is too long".into()) }
            match e.msg[..] {
                [0xFF, 0x51, a, b, c] => { let v = u32::from_be_bytes([0, a, b, c]); if v > 0 { tempos.push((at, bpm(v))) } }
                [0xFF, 0x58, n, d, ..] => if n > 0 && d <= 6 { sigs.push((at, n as i32, 1 << d)) },
                [0xFF, 0x03, ref n @ ..] if name.is_empty() => name = n.to_vec(),
                _ => evs.push((at, &e.msg[..])),
            }
        }
        let plays = evs.iter().any(|e| e.1[0] < 0xF0);
        let keep = |name: &[u8], evs: Vec<(i64, &[u8])>, extra: &mut Vec<Event>| {
            if !name.is_empty() { extra.push(Event { tick: 0, msg: [&[0xFF, 0x03], name].concat() }) }
            extra.extend(evs.into_iter().map(|(tick, m)| Event { tick, msg: m.to_vec() }));
        };
        if f.format == 0 {
            for c in 0..16u8 {
                let own: Vec<_> = evs.iter().copied().filter(|e| e.1[0] < 0xF0 && e.1[0] & 0x0F == c).collect();
                if !own.is_empty() { tracks.push((format!("Channel {}", c + 1).into_bytes(), own)) }
            }
            keep(&name, evs.into_iter().filter(|e| e.1[0] >= 0xF0).collect(), &mut extra);
        } else if plays || (k > 0 && !name.is_empty()) { tracks.push((name, evs)) }
        else { keep(&name, evs, &mut extra) }
    }
    extra.sort_by_key(|e| e.tick);

    // the tempo map: a marker wherever the file sets something
    let mut places: Vec<i64> = tempos.iter().map(|e| e.0).chain(sigs.iter().map(|e| e.0)).collect();
    places.sort_unstable();
    places.dedup();
    let (mut markers, mut now, mut time, mut last) = (Vec::new(), 120.0, 0.0, 0);
    for at in places {
        time += (at - last) as f64 / TPQ * 60.0 / now;
        last = at;
        if let Some(t) = tempos.iter().rev().find(|e| e.0 == at) { now = t.1 }
        let (num, den) = sigs.iter().rev().find(|e| e.0 == at).map_or((0, 0), |s| (s.1, s.2));
        markers.push(Marker { time, bpm: now, num, den, lin: false, flag: None });
    }
    let map = Map::new(markers);
    let stop = tracks.iter().flat_map(|t| t.1.iter()).map(|e| e.0).max().unwrap_or(0);
    let (_, bar) = map.measure_at((stop as f64 / TPQ - 1e-6).max(0.0));     // (ending on a barline: there)
    let (len, end) = (map.time(bar.qe), (bar.qe * TPQ).round() as i64);
    let tracks = tracks.into_iter().enumerate().map(|(k, (name, evs))| {
        let midi = midi(&evs, end).ok_or("this MIDI file couldn't be read")?;
        let item = Item { id: ids.next(), pos: 0.0, len, offs: 0.0, mute: false, loop_src: 0.0, clip: ids.next(), guid: ids.guid(),
                          store: Default::default(), midi: Rc::new(midi) };
        let name = if name.is_empty() { format!("Track {}", k + 1).into_bytes() } else { name };
        Ok(Track { id: ids.next(), guid: ids.guid(), name, items: vec![item], ..Track::default() })
    }).collect::<Result<Vec<_>, String>>()?;
    Ok(Read { song: Song { tracks, master: Track { id: ids.next(), guid: ids.guid(), ..Track::default() }, map: Rc::new(map) }, extra, rounded })
}

/// how far apart a gradual tempo's steps are, quarter notes
const RAMP: f64 = 0.25;

pub fn file(s: &Song, extra: &[Event]) -> Smf {
    let tick = |q: f64| (q * TPQ).round() as i64;
    let mut head: Vec<Event> = extra.to_vec();
    let tempo = |q: f64, b: f64| Event { tick: tick(q), msg: [&[0xFF, 0x51], &us(b).to_be_bytes()[1..]].concat() };
    let ms = &s.map.markers;
    for (i, m) in ms.iter().enumerate() {
        let q = s.map.marker_qn(i).unwrap_or(0.0);
        if q < -1e-6 { continue }
        if m.num > 0 && m.den > 0 {
            let clocks = (96 / m.den).clamp(1, 255) as u8;
            head.push(Event { tick: tick(q), msg: vec![0xFF, 0x58, m.num.clamp(1, 255) as u8, m.den.trailing_zeros() as u8, clocks, 8] });
        }
        head.push(tempo(q, m.bpm));
        if let (true, Some(to)) = (m.lin, s.map.marker_qn(i + 1)) {
            let mut x = ((q / RAMP).floor() + 1.0) * RAMP;
            while x < to - 1e-6 { head.push(tempo(x, s.map.bpm(x))); x += RAMP }
        }
    }
    head.sort_by_key(|e| e.tick);
    let mut tracks = vec![head];
    for t in s.tracks.iter().filter(|t| !t.items.is_empty()) {
        // (at one tick: the note-offs, what isn't a note, the note-ons, the end of a note of no length)
        let snd = s.sounding(t);
        let mut evs: Vec<(i64, u8, Vec<u8>)> = snd.others.into_iter().map(|(q, m)| (tick(q), 1, m)).collect();
        for (a, b, n) in snd.notes {
            let (a, b) = (tick(a), tick(b));
            evs.push((a, 2, vec![0x90 | n.chan, n.pitch, n.vel]));
            evs.push((b, if b > a { 0 } else { 3 }, vec![0x80 | n.chan, n.pitch, n.off]));
        }
        evs.sort_by_key(|e| (e.0, e.1));
        let name = Event { tick: 0, msg: [&[0xFF, 0x03], &t.name[..]].concat() };
        tracks.push([name].into_iter().chain(evs.into_iter().map(|(tick, _, msg)| Event { tick, msg })).collect());
    }
    Smf { format: 1, div: TPQ as u16, tracks }
}
