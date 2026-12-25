//! The app's sound on Windows and Linux: one General MIDI synthesizer (Windows' own; on Linux, a SoundFont's, played
//! by rustysynth), each track on a channel of its own with its instrument (its MIDI's program change, else its
//! name's: gm.rs), the drums on channel 10. Rust hands the messages over a little ahead (`send`); a thread sends each
//! at its time. macOS's is appkit/ravel_sound.m.

use std::collections::{BinaryHeap, HashMap};
use std::cmp::Reverse;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::gm::DRUMS;

/// what plays the messages (each a channel's, whole)
pub trait Synth: Send {
    fn short(&mut self, msg: [u8; 3]);
}

const DRUM_CHANNEL: u8 = 9;

/// a track's channel and instrument; own: its MIDI said which, not its name
struct Voice { channel: u8, program: i32, own: bool }

enum Job { At(Instant, u64, [u8; 3]), Quiet }

struct Sound { tx: Sender<Job>, voices: HashMap<usize, Voice>, order: u64 }

static SOUND: Mutex<Option<Sound>> = Mutex::new(None);

/// the thread that sends each message at its time
fn sending(rx: Receiver<Job>, mut synth: Box<dyn Synth>) {
    let mut due: BinaryHeap<Reverse<(Instant, u64, [u8; 3])>> = BinaryHeap::new();
    loop {
        let job = match due.peek() {
            Some(Reverse((at, ..))) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(j) => Some(j),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match rx.recv() { Ok(j) => Some(j), Err(_) => return },
        };
        match job {
            Some(Job::At(at, order, msg)) => due.push(Reverse((at, order, msg))),
            Some(Job::Quiet) => {
                due.clear();
                for c in 0..16u8 { for cc in [120u8, 123] { synth.short([0xB0 | c, cc, 0]) } }
            }
            None => {}
        }
        let now = Instant::now();
        while due.peek().is_some_and(|Reverse((at, ..))| *at <= now) {
            if let Some(Reverse((_, _, m))) = due.pop() { synth.short(m) }
        }
    }
}

fn with<T>(f: impl FnOnce(&mut Sound) -> T) -> Option<T> {
    let mut s = SOUND.lock().unwrap_or_else(|e| e.into_inner());
    if s.is_none() {
        let synth = crate::platform_synth()?;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("ravel sound".into()).spawn(move || sending(rx, synth)).ok()?;
        *s = Some(Sound { tx, voices: HashMap::new(), order: 0 });
    }
    s.as_mut().map(f)
}

impl Sound {
    fn at(&mut self, at: Instant, msg: [u8; 3]) {
        self.order += 1;
        let _ = self.tx.send(Job::At(at, self.order, msg));
    }
    /// a track's voice: a channel of its own (the 15 others shared in turn when there are more tracks)
    fn voice(&mut self, track: usize, named: i32, at: Instant) -> &mut Voice {
        if !self.voices.contains_key(&track) {
            let n = self.voices.values().filter(|v| v.channel != DRUM_CHANNEL).count() as u8;
            let channel = if named == DRUMS { DRUM_CHANNEL } else { [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15][(n % 15) as usize] };
            self.voices.insert(track, Voice { channel, program: -1, own: false });
        }
        let (channel, program, own) = { let v = &self.voices[&track]; (v.channel, v.program, v.own) };
        let want = if own { program } else { named };
        if want != program && channel != DRUM_CHANNEL && want != DRUMS {
            self.at(at, [0xC0 | channel, want as u8, 0]);
        }
        let v = self.voices.get_mut(&track).unwrap();
        v.program = want;
        v
    }
}

/// A message for a track's instrument (`named`: its name's), `wait` seconds from now
pub fn send(track: usize, named: i32, msg: &[u8], wait: f64) {
    if msg.is_empty() || msg.len() > 3 || msg[0] < 0x80 || msg[0] >= 0xF0 { return }      // (a sysex isn't played)
    let at = Instant::now() + Duration::from_secs_f64(wait.clamp(0.0, 10.0));
    with(|s| {
        let m = [msg[0], msg.get(1).copied().unwrap_or(0), msg.get(2).copied().unwrap_or(0)];
        let kind = m[0] & 0xF0;
        let v = s.voice(track, named, at);
        let channel = v.channel;
        if kind == 0xC0 {
            if m[0] & 0x0F != DRUM_CHANNEL && channel != DRUM_CHANNEL {
                v.own = true;
                v.program = m[1] as i32;
                s.at(at, [0xC0 | channel, m[1], 0]);
            }
            return;
        }
        // (the editor's dynamics may be on CC1, a vibrato here; its bank changes name another instrument's sounds)
        if kind == 0xB0 && matches!(m[1], 0 | 1 | 32) { return }
        s.at(at, [kind | channel, m[1], m[2]]);
    });
}

/// The file closed: what sounds ended, its tracks' channels let go (the next one's tracks have the same numbers)
pub fn clear() {
    let mut s = SOUND.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = s.as_mut() {
        let _ = s.tx.send(Job::Quiet);
        s.voices.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_on_channels_of_their_own() {
        let (tx, _rx) = mpsc::channel();
        let mut s = Sound { tx, voices: HashMap::new(), order: 0 };
        let now = Instant::now();
        assert_eq!(s.voice(5, 40, now).channel, 0);
        assert_eq!(s.voice(2, DRUMS, now).channel, DRUM_CHANNEL);
        assert_eq!(s.voice(7, 73, now).channel, 1);
        for t in 10..19 { s.voice(t, 0, now); }
        assert_eq!(s.voice(30, 0, now).channel, 12, "the twelfth: past the drums' channel");
        assert_eq!(s.voice(5, 41, now).program, 41, "its name changed: its instrument too");
    }
}
