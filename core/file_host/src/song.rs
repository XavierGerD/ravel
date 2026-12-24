//! What a project is here: tracks, their items, each with its MIDI, and the tempo map. A track, an
//! item and a clip keep their number for good (the core's handles), across undo too. Cheap to copy
//! whole (an undo step is a copy): the MIDI is shared until it changes.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::tempo::Map;

/// ticks a quarter note, as REAPER's own MIDI (the core counts in them)
pub const TPQ: f64 = 960.0;

pub type Store = BTreeMap<String, Vec<u8>>;

#[derive(Clone, Debug, PartialEq)]
pub struct NoteEv { pub start: i64, pub end: i64, pub chan: u8, pub pitch: u8, pub vel: u8, /** its note-off's velocity */ pub off: u8, pub sel: bool, pub muted: bool }
/// a controller, program change, pitch bend or pressure
#[derive(Clone, Debug, PartialEq)]
pub struct CcEv { pub t: i64, pub kind: u8, pub chan: u8, pub d1: u8, pub d2: u8, pub sel: bool, pub muted: bool, pub shape: u8, pub tension: f64 }
/// a sysex or a text (its whole message), kept as it is
#[derive(Clone, Debug, PartialEq)]
pub struct TextEv { pub t: i64, pub flag: u8, pub msg: Vec<u8> }

#[derive(Clone, Debug, Default)]
pub struct Midi { pub notes: Vec<NoteEv>, pub ccs: Vec<CcEv>, pub texts: Vec<TextEv>, hash: OnceCell<[String; 2]> }

impl Midi {
    pub fn sort(&mut self) {
        self.notes.sort_by_key(|n| (n.start, n.pitch));
        self.ccs.sort_by_key(|c| c.t);
        self.texts.sort_by_key(|c| c.t);
    }

    /// as REAPER hands a take's events over (MIDI_GetAllEvts): per event an int32 offset from the one
    /// before, a flags byte (1 selected, 2 muted; a CC's shape in the high bits), the message with an
    /// int32 length; an all-notes-off at the end of the item
    pub fn raw(&self, end: i64) -> Vec<u8> {
        // (at one tick: the note-offs, then what starts there, then the end of a note of no length)
        let mut evs: Vec<(i64, u8, u8, Vec<u8>)> = Vec::with_capacity(self.notes.len() * 2 + self.ccs.len());
        let flag = |sel: bool, muted: bool| sel as u8 | (muted as u8) << 1;
        for n in &self.notes {
            let f = flag(n.sel, n.muted);
            evs.push((n.start, 1, f, vec![0x90 | n.chan, n.pitch, n.vel]));
            evs.push((n.end, if n.end > n.start { 0 } else { 2 }, f, vec![0x80 | n.chan, n.pitch, n.off]));
        }
        for c in &self.ccs { evs.push((c.t, 1, flag(c.sel, c.muted) | c.shape << 4, c.msg())) }
        for x in &self.texts { evs.push((x.t, 1, x.flag, x.msg.clone())) }
        evs.sort_by_key(|e| (e.0, e.1));
        let stop = end.max(evs.last().map_or(0, |e| e.0));
        evs.push((stop, 3, 0, vec![0xB0, 123, 0]));
        let (mut out, mut last) = (Vec::new(), 0);
        for (t, _, flag, msg) in evs {
            out.extend(((t - last) as i32).to_le_bytes());
            out.push(flag);
            out.extend((msg.len() as u32).to_le_bytes());
            out.extend(msg);
            last = t;
        }
        out
    }

    /// ...and as it's given them: the notes paired in order by pitch and channel (a stray note-off
    /// dropped, a note without one kept to the end). None: not such a text whole
    pub fn from_raw(b: &[u8]) -> Option<Midi> {
        let (mut m, mut open) = (Midi::default(), BTreeMap::<(u8, u8), std::collections::VecDeque<usize>>::new());
        let (mut at, mut t) = (0usize, 0i64);
        while at < b.len() {
            let head = b.get(at..at + 9)?;
            t += i32::from_le_bytes(head[..4].try_into().ok()?) as i64;
            let flag = head[4];
            let len = u32::from_le_bytes(head[5..].try_into().ok()?) as usize;
            let msg = b.get(at + 9..(at + 9).checked_add(len)?)?;
            at += 9 + len;
            let Some(&status) = msg.first() else { continue };
            let (sel, muted) = (flag & 1 != 0, flag & 2 != 0);
            if status >= 0xF0 { m.texts.push(TextEv { t, flag, msg: msg.to_vec() }); continue }
            let d = |k: usize| msg.get(k).copied().unwrap_or(0) & 0x7F;
            let (kind, chan) = (status & 0xF0, status & 0x0F);
            match kind {
                0x90 if d(2) > 0 => {
                    open.entry((chan, d(1))).or_default().push_back(m.notes.len());
                    m.notes.push(NoteEv { start: t, end: -1, chan, pitch: d(1), vel: d(2), off: 0, sel, muted });
                }
                0x80 | 0x90 => if let Some(i) = open.get_mut(&(chan, d(1))).and_then(|o| o.pop_front()) {
                    (m.notes[i].end, m.notes[i].off) = (t, d(2));
                },
                0xB0 if d(1) == 123 && at == b.len() => {}
                0xA0.. => m.ccs.push(CcEv { t, kind, chan, d1: d(1), d2: d(2), sel, muted, shape: flag >> 4, tension: 0.0 }),
                _ => {}
            }
        }
        for i in open.into_values().flatten() { m.notes[i].end = t.max(m.notes[i].start) }
        m.sort();
        Some(m)
    }

    /// a text of all its events, and one of its notes, that change only when they do (kept with the
    /// project: the same when it's opened again)
    pub fn hashes(&self) -> &[String; 2] {
        self.hash.get_or_init(|| {
            let of = |m: &Midi| {
                let mut h = [0xcbf2_9ce4_8422_2325u64, 0x6c62_272e_07bb_0142];
                for b in m.raw(0) { for (k, h) in h.iter_mut().enumerate() { *h = (*h ^ (b as u64 + k as u64 * 0x9E37)).wrapping_mul(0x100_0000_01b3) } }
                for c in &m.ccs { h[0] = (h[0] ^ c.tension.to_bits()).wrapping_mul(0x100_0000_01b3) }
                format!("{:016x}{:016x}", h[0], h[1])
            };
            [of(self), of(&Midi { notes: self.notes.clone(), ..Midi::default() })]
        })
    }
}
impl CcEv {
    pub fn msg(&self) -> Vec<u8> {
        let status = self.kind | self.chan;
        if crate::smf::data_len(status) == 1 { vec![status, self.d1] } else { vec![status, self.d1, self.d2] }
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: usize,
    /// seconds
    pub pos: f64,
    pub len: f64,
    /// how much of its MIDI comes before it (quarter notes)
    pub offs: f64,
    pub mute: bool,
    pub loop_src: f64,
    /// its clip: its number, a lasting name, what's stored with it, its MIDI
    pub clip: usize,
    pub guid: String,
    pub store: Store,
    pub midi: Rc<Midi>,
}
impl Item {
    /// its MIDI to change
    pub fn edit(&mut self) -> &mut Midi {
        let m = Rc::make_mut(&mut self.midi);
        m.hash = OnceCell::new();
        m
    }
}

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub id: usize,
    pub guid: String,
    pub name: Vec<u8>,
    /// its numbers by REAPER's names (I_FOLDERDEPTH...)
    pub values: BTreeMap<String, f64>,
    pub store: Store,
    pub items: Vec<Item>,
    /// the track that plays it (Host::midi_send)
    pub send: Option<usize>,
}
/// what a track's numbers are while it's heard or played: no part of an undo step
pub const LIVE: [&str; 4] = ["I_RECARM", "I_RECMON", "I_RECINPUT", "I_SOLO"];
impl Track {
    pub fn value(&self, key: &str) -> f64 { self.values.get(key).copied().unwrap_or(if key == "B_MAINSEND" { 1.0 } else { 0.0 }) }
}

#[derive(Clone, Debug)]
pub struct Song { pub tracks: Vec<Track>, pub master: Track, pub map: Rc<Map> }

impl Song {
    /// where tick 0 of an item's MIDI is, in quarter notes
    pub fn zero(&self, it: &Item) -> f64 { self.map.qn(it.pos) - it.offs }
    pub fn span(&self, it: &Item) -> (f64, f64) { (self.map.qn(it.pos), self.map.qn(it.pos + it.len)) }
    /// the tick of its MIDI an item ends at
    pub fn end_tick(&self, it: &Item) -> i64 { ((self.span(it).1 - self.zero(it)) * TPQ).round() as i64 }
    pub fn track(&self, id: usize) -> Option<&Track> { if id == self.master.id { Some(&self.master) } else { self.tracks.iter().find(|t| t.id == id) } }
    pub fn track_mut(&mut self, id: usize) -> Option<&mut Track> {
        if id == self.master.id { Some(&mut self.master) } else { self.tracks.iter_mut().find(|t| t.id == id) }
    }
    pub fn items(&self) -> impl Iterator<Item = (&Track, &Item)> { self.tracks.iter().flat_map(|t| t.items.iter().map(move |i| (t, i))) }
    /// when the last item ends, seconds
    pub fn end(&self) -> f64 { self.items().map(|(_, i)| i.pos + i.len).fold(0.0, f64::max) }

    /// a track's MIDI as it sounds: (seconds or whatever `at` makes of quarter notes...) its notes
    /// (start, end) and its other events, in quarter notes, cut to their items; a CC's curve as steps
    pub fn sounding(&self, t: &Track) -> Sounding {
        let mut out = Sounding::default();
        for it in t.items.iter().filter(|i| !i.mute) {
            let (zero, (qs, qe)) = (self.zero(it), self.span(it));
            // (a place a hair before the item's start is its start)
            let inside = |tick: i64| { let q = zero + tick as f64 / TPQ; (q > qs - 1e-6 && q < qe - 1e-6).then_some(q.max(0.0)) };
            for n in it.midi.notes.iter().filter(|n| !n.muted) {
                if let Some(q) = inside(n.start) { out.notes.push((q, (zero + n.end as f64 / TPQ).min(qe), n.clone())) }
            }
            for x in &it.midi.texts { if let Some(q) = inside(x.t) { out.others.push((q, x.msg.clone())) } }
            let ccs: Vec<&CcEv> = it.midi.ccs.iter().filter(|c| !c.muted).collect();
            for (i, c) in ccs.iter().enumerate() {
                if let Some(q) = inside(c.t) { out.others.push((q, c.msg())) }
                if c.shape == 0 || c.kind != 0xB0 { continue }
                let Some(to) = ccs[i + 1..].iter().find(|x| (x.kind, x.chan, x.d1) == (c.kind, c.chan, c.d1) && x.t > c.t) else { continue };
                let (mut t, mut last) = (c.t + STEP, c.d2);
                while t < to.t {
                    let x = curve(c.shape, c.tension, (t - c.t) as f64 / (to.t - c.t) as f64);
                    let v = (c.d2 as f64 + (to.d2 as f64 - c.d2 as f64) * x).round() as u8;
                    if v != last { if let Some(q) = inside(t) { out.others.push((q, vec![c.kind | c.chan, c.d1, v])) } }
                    last = v;
                    t += STEP;
                }
            }
        }
        out.notes.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.others.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }
}
/// ticks between a CC curve's steps
const STEP: i64 = 20;
/// how far along a CC curve is (REAPER's shapes: 1 linear, 2 slow start and end, 3 fast start, 4 fast
/// end, 5 Bézier, by its tension)
fn curve(shape: u8, tension: f64, x: f64) -> f64 {
    match shape {
        2 => x * x * (3.0 - 2.0 * x),
        3 => 1.0 - (1.0 - x).powi(3),
        4 => x.powi(3),
        5 if tension > 0.0 => x.powf(1.0 + 4.0 * tension),
        5 => 1.0 - (1.0 - x).powf(1.0 - 4.0 * tension),
        _ => x,
    }
}
#[derive(Default, Debug)]
pub struct Sounding { pub notes: Vec<(f64, f64, NoteEv)>, pub others: Vec<(f64, Vec<u8>)> }

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: i64, end: i64, pitch: u8) -> NoteEv { NoteEv { start, end, chan: 1, pitch, vel: 80, off: 5, sel: pitch == 62, muted: pitch == 64 } }

    #[test]
    fn raw_both_ways() {
        let cc = |t, d2, shape| CcEv { t, kind: 0xB0, chan: 0, d1: 1, d2, sel: false, muted: false, shape, tension: 0.0 };
        let mut m = Midi { notes: vec![note(0, 960, 60), note(960, 1920, 60), note(480, 480, 62), note(0, 100, 64)],
                           ccs: vec![cc(0, 10, 1), cc(960, 90, 0), CcEv { kind: 0xC0, d1: 7, d2: 0, ..cc(5, 0, 0) }],
                           texts: vec![TextEv { t: 3, flag: 0, msg: vec![0xFF, 1, b'a'] }], ..Midi::default() };
        m.sort();
        let back = Midi::from_raw(&m.raw(3840)).unwrap();
        assert_eq!((&back.notes, &back.ccs, &back.texts), (&m.notes, &m.ccs, &m.texts), "one note ending as the next starts, one of no length");
        assert_eq!(back.hashes(), m.hashes());
        assert!(Midi::from_raw(&m.raw(0)[..20]).is_none(), "cut short: not taken");
        let open = [&0i32.to_le_bytes()[..], &[0], &3u32.to_le_bytes(), &[0x90, 60, 9], &50i32.to_le_bytes(), &[0], &3u32.to_le_bytes(), &[0xB0, 123, 0]].concat();
        assert_eq!(Midi::from_raw(&open).unwrap().notes[0].end, 50, "no note-off: to the end");
    }
}
