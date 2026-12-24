//! Keyswitch notes (MIDI_PROFILES.md, phase 3): what a profile's keyswitch rules make of the
//! markings (link::keyswitches) written into a clip's MIDI as short notes, and known as the
//! editor's (P_EXT ScoreEditor.ksnotes: "ppq:pitch" each, as ornament notes are kept), so the
//! next rendering replaces them and the score leaves them out. A note on one of the profile's
//! keyswitch pitches drawn by hand is left out of the score too (by its pitch). A program change
//! rule is written the same way, as a program change message (link::PROGRAM).

use std::collections::HashSet;

use score_host::{Clip, Host};

use crate::link::KsNote;
use crate::profiles::{Profile, Value};

/// the editor's keyswitch notes in a clip: "ppq:pitch" each, space apart
pub const KEY: &str = "ScoreEditor.ksnotes";

/// What a track plays, as the MIDI Setup's warning needs it (phase 3, step 3): the pitches its
/// notes are on and the lowest and highest, the editor's keyswitch notes aside. A keyswitch there
/// would take the instrument's own notes out of the score.
pub fn played(h: &dyn Host, track: score_host::Track) -> (HashSet<i64>, Option<(i64, i64)>) {
    let mut pitches = HashSet::new();
    for clip in h.track_clips(track) {
        let mine = written(h, clip);
        for n in h.notes(clip) {
            if n.muted || mine.contains(&key_of((n.start + 0.5).floor() as i64, n.pitch as i64)) { continue; }
            pitches.insert(n.pitch as i64);
        }
    }
    let span = pitches.iter().min().zip(pitches.iter().max()).map(|(&a, &b)| (a, b));
    (pitches, span)
}

/// the markings of a profile whose keyswitch is on a pitch a track's notes are on ("on") or between
/// its lowest and highest ("inside")
pub fn on_played(h: &dyn Host, p: &Profile, track: score_host::Track) -> Vec<(&'static str, &'static str)> {
    let (pitches, span) = played(h, track);
    p.rules.iter().filter(|(_, r)| r.get("type").is_some_and(|t| t.str_is("keyswitch"))).filter_map(|(id, r)| {
        let n = r.get("note").and_then(Value::int)?;
        if pitches.contains(&n) { Some((*id, "on")) } else { span.filter(|&(a, b)| n >= a && n <= b).map(|_| (*id, "inside")) }
    }).collect()
}

/// how long a keyswitch note is: a 64th, at least a tick
const LEN_QN: f64 = 1.0 / 16.0;

fn key_of(ppq: i64, pitch: i64) -> String { format!("{ppq}:{pitch}") }

/// the editor's keyswitch notes in a clip, by "ppq:pitch"
pub fn written(h: &dyn Host, clip: Clip) -> HashSet<String> {
    h.clip_get(clip, KEY).unwrap_or_default().split_whitespace().map(str::to_owned).collect()
}

fn ppq_of(tok: &str) -> Option<i64> { tok.split(':').next()?.parse().ok() }

/// A clip's keyswitch notes made `want` where `within` says (by ppq; elsewhere the editor's as
/// they are): the editor's notes there taken out (each note-on at its place and its note-off),
/// `want`'s put in, and the list kept. Only the editor's: a note on a keyswitch pitch drawn by
/// hand stays. How many keyswitch notes changed (0: the MIDI as it was).
pub fn write(h: &dyn Host, clip: Clip, want: &[KsNote], within: &dyn Fn(i64) -> bool) -> usize {
    let had = written(h, clip);
    let mut keep: Vec<String> = had.iter().filter(|k| ppq_of(k).is_none_or(|p| !within(p))).cloned().collect();
    let gone: HashSet<&String> = had.iter().filter(|k| ppq_of(k).is_some_and(|p| within(p))).collect();
    let add: Vec<&KsNote> = want.iter().filter(|n| within(n.ppq)).collect();
    let now: HashSet<String> = add.iter().map(|n| key_of(n.ppq, n.ks.pitch)).collect();
    let changed = gone.iter().filter(|k| !now.contains(**k)).count() + now.iter().filter(|k| !gone.contains(k)).count();
    // (one that stays but plays otherwise: a library may tell two articulations by one key's velocity)
    let changed = if changed > 0 || add.is_empty() { changed } else {
        let there: Vec<(i64, i64, i64, i64)> = h.midi_raw(clip).map_or(Vec::new(), |b| crate::notes::parse(&b).into_iter()
            .filter(|(_, _, m)| m.len() >= 3 && m[0] & 0xF0 == 0x90 && m[2] > 0)
            .map(|(t, _, m)| (t, m[1] as i64, m[2] as i64, (m[0] & 0x0F) as i64)).collect());
        add.iter().filter(|n| !n.ks.is_program() && there.iter().any(|&(t, p, ..)| (t, p) == (n.ppq, n.ks.pitch))
            && !there.contains(&(n.ppq, n.ks.pitch, n.ks.vel.clamp(1, 127), n.ks.chan & 0x0F))).count()
    };
    if changed > 0 {
        let Some(buf) = h.midi_raw(clip) else { return 0 };
        // (t, flag, msg, note-off, an order: at one time note-offs first, then the keyswitches'
        // note-ons, so a library switches before the note it plays, then the rest as they were)
        let mut evs: Vec<(i64, u8, Vec<u8>, bool, i64)> = Vec::new();
        let mut open: Vec<(i64, u8)> = Vec::new();            // (a removed note-on's pitch and channel: its note-off goes too)
        for (t, flag, msg) in crate::notes::parse(&buf) {
            let b1 = msg.first().copied().unwrap_or(0);
            let kind = b1 & 0xF0;
            let note = (kind == 0x80 || kind == 0x90) && msg.len() >= 3;
            // (a program change of the editor's: its place's key with the program, link::PROGRAM)
            if kind == 0xC0 && msg.len() >= 2 && gone.contains(&key_of(t, crate::link::PROGRAM + msg[1] as i64)) { continue; }
            if note {
                let (pitch, chan) = (msg[1] as i64, b1 & 0x0F);
                let off = kind == 0x80 || msg[2] == 0;
                if !off && gone.contains(&key_of(t, pitch)) { open.push((pitch, chan)); continue; }
                if off {
                    if let Some(i) = open.iter().position(|&(p, c)| p == pitch && c == chan) { open.remove(i); continue; }
                }
                let n = evs.len() as i64;
                evs.push((t, flag, msg, off, n));
                continue;
            }
            let n = evs.len() as i64;
            evs.push((t, flag, msg, false, n));
        }
        let tail = match evs.last() {
            Some(e) if e.2.first().copied().unwrap_or(0) & 0xF0 == 0xB0 && e.2.get(1) == Some(&123) => evs.pop(),
            _ => None,
        };
        for k in &add {
            if k.ks.is_program() {
                // (a program change: one message, before the notes at its time)
                let ch = (k.ks.chan & 0x0F) as u8;
                evs.push((k.ppq, 0, vec![0xC0 | ch, (k.ks.pitch - crate::link::PROGRAM) as u8], false, -2));
                continue;
            }
            let len = h.clip_qn(clip, k.ppq as f64).and_then(|q| h.clip_ppq(clip, q + LEN_QN)).map_or(60, |e| (e - k.ppq as f64).round() as i64).max(1);
            let ch = (k.ks.chan & 0x0F) as u8;
            let n = evs.len() as i64;
            evs.push((k.ppq, 0, vec![0x90 | ch, k.ks.pitch as u8, k.ks.vel.clamp(1, 127) as u8], false, -1));
            evs.push((k.ppq + len, 0, vec![0x80 | ch, k.ks.pitch as u8, 0], true, n));
        }
        evs.sort_by(|a, b| a.0.cmp(&b.0).then(b.3.cmp(&a.3)).then(a.4.cmp(&b.4)));
        let mut out: Vec<u8> = Vec::with_capacity(buf.len() + 32 * add.len());
        let mut last = 0i64;
        let mut pack = |t: i64, flag: u8, msg: &[u8], last: &mut i64| {
            out.extend_from_slice(&((t - *last) as i32).to_le_bytes());
            out.push(flag);
            out.extend_from_slice(&(msg.len() as u32).to_le_bytes());
            out.extend_from_slice(msg);
            *last = t;
        };
        for e in &evs { pack(e.0, e.1, &e.2, &mut last); }
        if let Some(t) = tail { let at = t.0.max(last); pack(at, t.1, &t.2, &mut last); }
        h.set_midi_raw(clip, &out);
    }
    keep.extend(now);
    keep.sort();
    let text = keep.join(" ");
    if h.clip_get(clip, KEY).unwrap_or_default() != text { h.clip_set(clip, KEY, &text); }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::{Keyswitch, KsNote};
    use score_host::Cc;
    use std::cell::RefCell;
    use std::collections::HashMap;

    struct Raw { raw: RefCell<Vec<u8>>, ext: RefCell<HashMap<String, String>> }
    impl Host for Raw {
        fn clip_get(&self, _: Clip, k: &str) -> Option<String> { self.ext.borrow().get(k).cloned() }
        fn clip_set(&self, _: Clip, k: &str, v: &str) -> bool { self.ext.borrow_mut().insert(k.into(), v.into()); true }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn clip_qn(&self, _: Clip, ppq: f64) -> Option<f64> { Some(ppq / 960.0) }
        fn clip_ppq(&self, _: Clip, qn: f64) -> Option<f64> { Some(qn * 960.0) }
        fn midi_raw(&self, _: Clip) -> Option<Vec<u8>> { Some(self.raw.borrow().clone()) }
        fn set_midi_raw(&self, _: Clip, raw: &[u8]) -> bool { *self.raw.borrow_mut() = raw.to_vec(); true }
    }
    fn raw_of(evs: &[(i64, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut last = 0;
        for (t, m) in evs {
            out.extend_from_slice(&((t - last) as i32).to_le_bytes());
            out.push(0);
            out.extend_from_slice(&(m.len() as u32).to_le_bytes());
            out.extend_from_slice(m);
            last = *t;
        }
        out
    }
    /// the notes in the raw MIDI: (start, pitch, end)
    fn notes(h: &Raw) -> Vec<(i64, u8, i64)> {
        let evs = crate::notes::parse(&h.raw.borrow());
        let mut out = Vec::new();
        for (i, (t, _, m)) in evs.iter().enumerate() {
            if m[0] & 0xF0 == 0x90 && m[2] > 0 {
                let e = evs[i + 1..].iter().find(|(_, _, x)| (x[0] & 0xF0 == 0x80 || (x[0] & 0xF0 == 0x90 && x[2] == 0)) && x[1] == m[1]).map(|e| e.0).unwrap();
                out.push((*t, m[1], e));
            }
        }
        out
    }
    fn ks(ppq: i64, pitch: i64) -> KsNote { KsNote { ppq, ks: Keyswitch { pitch, vel: 100, chan: 0 } } }

    #[test]
    fn written_replaced_and_kept_apart() {
        let clip = Clip(std::ptr::null_mut());
        // a played note (C4) and a CC; the all-notes-off at the end stays last
        let h = Raw { raw: RefCell::new(raw_of(&[(0, vec![0x90, 60, 90]), (0, vec![0xB0, 1, 40]), (960, vec![0x80, 60, 0]), (1920, vec![0xB0, 123, 0])])),
                      ext: RefCell::new(HashMap::new()) };
        assert_eq!(write(&h, clip, &[ks(-1, 24), ks(959, 23)], &|_| true), 2);
        assert_eq!(notes(&h), vec![(-1, 24, 59), (0, 60, 960), (959, 23, 1019)], "a 64th each, the played note as it was");
        assert_eq!(h.ext.borrow().get(KEY).cloned(), Some("-1:24 959:23".into()));
        let order: Vec<u8> = crate::notes::parse(&h.raw.borrow()).iter().filter(|(t, _, m)| *t == 0 && m[0] & 0xF0 == 0x90).map(|e| e.2[1]).collect();
        assert_eq!(order, vec![60], "(the C1 at -1 here; one at a note's own time goes first: below)");
        let last = crate::notes::parse(&h.raw.borrow()).last().cloned().unwrap();
        assert_eq!(last.2, vec![0xB0, 123, 0], "the all-notes-off still last");
        // the same again: nothing written
        assert_eq!(write(&h, clip, &[ks(-1, 24), ks(959, 23)], &|_| true), 0);
        // one key, another velocity (legato on and off on one note): written again, once
        let soft = KsNote { ppq: 959, ks: Keyswitch { pitch: 23, vel: 1, chan: 0 } };
        let vel = |h: &Raw| crate::notes::parse(&h.raw.borrow()).iter().find(|(t, _, m)| *t == 959 && m[0] == 0x90).unwrap().2[2];
        assert_eq!((write(&h, clip, &[ks(-1, 24), soft], &|_| true), vel(&h)), (1, 1));
        assert_eq!(write(&h, clip, &[ks(-1, 24), soft], &|_| true), 0);
        assert_eq!((write(&h, clip, &[ks(-1, 24), ks(959, 23)], &|_| true), vel(&h)), (1, 100));
        // a keyswitch drawn by hand (C1 at 480) is the MIDI's: left alone when the editor's change
        let mut evs = crate::notes::parse(&h.raw.borrow()).into_iter().map(|(t, _, m)| (t, m)).collect::<Vec<_>>();
        evs.push((480, vec![0x90, 24, 100]));
        evs.push((500, vec![0x80, 24, 0]));
        let tail = evs.remove(evs.iter().position(|e| e.1 == vec![0xB0, 123, 0]).unwrap());
        evs.sort_by_key(|e| e.0);
        evs.push(tail);
        *h.raw.borrow_mut() = raw_of(&evs);
        assert_eq!(write(&h, clip, &[ks(959, 26)], &|_| true), 3, "two gone, one new");
        assert_eq!(notes(&h), vec![(0, 60, 960), (480, 24, 500), (959, 26, 1019)]);
        // only within a span: the editor's outside it kept
        assert_eq!(write(&h, clip, &[ks(100, 25)], &|p| p < 500), 1);
        assert_eq!(notes(&h), vec![(0, 60, 960), (100, 25, 160), (480, 24, 500), (959, 26, 1019)]);
        assert_eq!(h.ext.borrow().get(KEY).cloned(), Some("100:25 959:26".into()));
        // a keyswitch at a note's own time: its note-on first
        write(&h, clip, &[ks(0, 27)], &|p| p < 50);
        let at0: Vec<u8> = crate::notes::parse(&h.raw.borrow()).iter().filter(|(t, _, m)| *t == 0 && m[0] & 0xF0 == 0x90).map(|e| e.2[1]).collect();
        assert_eq!(at0, vec![27, 60], "the keyswitch before the note it switches");
        // a program change (link::PROGRAM + 4: program 5), before the notes at its time; then gone
        let pc = KsNote { ppq: 0, ks: Keyswitch { pitch: crate::link::PROGRAM + 4, vel: 0, chan: 0 } };
        write(&h, clip, &[pc], &|p| p < 50);
        let at0: Vec<Vec<u8>> = crate::notes::parse(&h.raw.borrow()).into_iter().filter(|(t, _, _)| *t == 0).map(|e| e.2).filter(|m| m[0] & 0xF0 != 0xB0).collect();
        assert_eq!(at0[0], vec![0xC0, 4], "the program change first: {at0:?}");
        assert!(h.ext.borrow().get(KEY).unwrap().contains("0:132"));
        write(&h, clip, &[], &|p| p < 50);
        assert!(!crate::notes::parse(&h.raw.borrow()).iter().any(|(_, _, m)| m[0] & 0xF0 == 0xC0), "the editor's program change gone");
        // none wanted: the editor's all gone, the hand's kept
        write(&h, clip, &[], &|_| true);
        assert_eq!(notes(&h), vec![(0, 60, 960), (480, 24, 500)]);
        assert_eq!(h.ext.borrow().get(KEY).cloned(), Some(String::new()));
    }
}
