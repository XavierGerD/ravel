//! The MIDI keyboards (midir: ALSA's sequencer), each port's messages kept with the time they came, for the editor's
//! frames to take (`taken`): a note played enters the score, as in REAPER.

use std::sync::mpsc::{channel, Receiver};
use std::time::Instant;

use midir::{Ignore, MidiInput, MidiInputConnection};

pub struct Inputs { _ports: Vec<MidiInputConnection<()>>, rx: Receiver<(Instant, Vec<u8>)> }

/// Every input there is, listened to (none: no MIDI, or no keyboard)
pub fn listen() -> Option<Inputs> {
    let (tx, rx) = channel();
    let probe = MidiInput::new("Ravel").ok()?;
    let ports = probe.ports();
    let mut kept = Vec::new();
    for (i, port) in ports.iter().enumerate() {
        let Ok(mut input) = MidiInput::new("Ravel") else { continue };
        input.ignore(Ignore::All);
        let name = input.port_name(port).unwrap_or_default();
        // (Midi Through, and the app's own ports, aren't keyboards)
        if name.contains("Midi Through") || name.starts_with("Ravel") { continue }
        let tx = tx.clone();
        if let Ok(c) = input.connect(port, &format!("Ravel in {i}"), move |_, msg, _| { let _ = tx.send((Instant::now(), msg.to_vec())); }, ()) {
            kept.push(c);
        }
    }
    Some(Inputs { _ports: kept, rx })
}

impl Inputs {
    /// what came since the last time: each message, how long ago (seconds)
    pub fn taken(&self) -> Vec<(Vec<u8>, f64)> {
        let now = Instant::now();
        self.rx.try_iter().filter(|(_, m)| !m.is_empty() && m[0] >= 0x80 && m[0] < 0xF0).map(|(at, m)| (m, now.duration_since(at).as_secs_f64())).collect()
    }
}
