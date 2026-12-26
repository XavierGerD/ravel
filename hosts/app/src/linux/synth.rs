//! The app's sound on Linux: a General MIDI SoundFont (the system's: a package such as fluid-soundfont-gm puts one
//! in /usr/share/sounds/sf2), played by rustysynth into the default output (cpal: ALSA, which PipeWire and
//! PulseAudio take too). sound.rs sends it the messages at their times.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};

use crate::sound::Synth;

/// where a General MIDI SoundFont may be: $RAVEL_SOUNDFONT, then the distributions' places
pub fn soundfonts() -> Vec<PathBuf> {
    let mut at: Vec<PathBuf> = std::env::var_os("RAVEL_SOUNDFONT").map(PathBuf::from).into_iter().collect();
    for p in [
        "/usr/share/sounds/sf2/default-GM.sf2",
        "/usr/share/sounds/sf2/FluidR3_GM.sf2",
        "/usr/share/soundfonts/default.sf2",
        "/usr/share/soundfonts/FluidR3_GM.sf2",
        "/usr/share/soundfonts/FluidR3_GM2-2.sf2",
        "/usr/share/sounds/sf2/TimGM6mb.sf2",
        "/usr/share/sounds/sf2/GeneralUser-GS.sf2",
        "/usr/share/soundfonts/GeneralUser-GS.sf2",
    ] {
        at.push(PathBuf::from(p));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let own = PathBuf::from(home).join(".local/share/soundfonts");
        if let Ok(d) = std::fs::read_dir(&own) {
            let mut found: Vec<PathBuf> = d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sf2"))).collect();
            found.sort();
            at.extend(found);
        }
    }
    at
}

struct Out { synth: Arc<Mutex<Synthesizer>> }

impl Synth for Out {
    fn short(&mut self, msg: [u8; 3]) {
        let mut s = self.synth.lock().unwrap_or_else(|e| e.into_inner());
        s.process_midi_message((msg[0] & 0x0F) as i32, (msg[0] & 0xF0) as i32, msg[1] as i32, msg[2] as i32);
    }
}

/// Why there's no sound, when there's none (told once, by the app)
pub static WHY: Mutex<Option<String>> = Mutex::new(None);
fn failed(why: String) -> Option<Box<dyn Synth>> {
    eprintln!("Ravel: no sound: {why}");
    *WHY.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
    None
}

/// The synthesizer, playing into the default output from now on (its stream kept by a thread of its own)
pub fn synth() -> Option<Box<dyn Synth>> {
    let Some(path) = soundfonts().into_iter().find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sf2")) && p.is_file()) else {
        return failed("Ravel plays the score with a General MIDI SoundFont, and none was found. Install one (on Debian and Ubuntu: \
                       sudo apt install fluid-soundfont-gm), or set RAVEL_SOUNDFONT to the path of a .sf2 file, then start Ravel again.".into());
    };
    let font = match std::fs::File::open(&path).map_err(|e| e.to_string()).and_then(|mut f| SoundFont::new(&mut f).map_err(|e| format!("{e:?}"))) {
        Ok(f) => Arc::new(f),
        Err(e) => return failed(format!("{} couldn't be read: {e}", path.display())),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    // (cpal's stream stays on the thread that made it)
    std::thread::Builder::new().name("ravel-audio".into()).spawn(move || {
        let made = (|| -> Result<(cpal::Stream, Arc<Mutex<Synthesizer>>), String> {
            let host = cpal::default_host();
            let device = host.default_output_device().ok_or("there's no sound output")?;
            let config = device.default_output_config().map_err(|e| e.to_string())?;
            let channels = config.channels() as usize;
            let rate = config.sample_rate();
            let format = config.sample_format();
            let settings = SynthesizerSettings::new(rate as i32);
            let synth = Arc::new(Mutex::new(Synthesizer::new(&font, &settings).map_err(|e| format!("{e:?}"))?));
            let s = synth.clone();
            let (mut left, mut right) = (Vec::<f32>::new(), Vec::<f32>::new());
            let mut render = move |out: &mut dyn FnMut(usize, f32), frames: usize| {
                left.resize(frames, 0.0);
                right.resize(frames, 0.0);
                s.lock().unwrap_or_else(|e| e.into_inner()).render(&mut left, &mut right);
                for i in 0..frames {
                    for c in 0..channels { out(i * channels + c, if c % 2 == 0 { left[i] } else { right[i] }) }
                }
            };
            let config: cpal::StreamConfig = config.into();
            let err = |e: cpal::Error| eprintln!("Ravel: sound: {e}");
            let stream = match format {
                cpal::SampleFormat::F32 => device.build_output_stream(config, move |d: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    let n = d.len() / channels;
                    render(&mut |i, v| d[i] = v, n)
                }, err, None),
                cpal::SampleFormat::I16 => device.build_output_stream(config, move |d: &mut [i16], _: &cpal::OutputCallbackInfo| {
                    let n = d.len() / channels;
                    render(&mut |i, v| d[i] = (v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16, n)
                }, err, None),
                cpal::SampleFormat::I32 => device.build_output_stream(config, move |d: &mut [i32], _: &cpal::OutputCallbackInfo| {
                    let n = d.len() / channels;
                    render(&mut |i, v| d[i] = (v.clamp(-1.0, 1.0) as f64 * i32::MAX as f64) as i32, n)
                }, err, None),
                f => return Err(format!("the output's samples ({f:?}) aren't ones Ravel writes")),
            }.map_err(|e| e.to_string())?;
            stream.play().map_err(|e| e.to_string())?;
            Ok((stream, synth))
        })();
        match made {
            Ok((_stream, synth)) => {
                let _ = tx.send(Ok(synth));
                loop { std::thread::park() }               // (the stream kept, for as long as the app runs)
            }
            Err(e) => { let _ = tx.send(Err(e)); }
        }
    }).ok()?;
    match rx.recv() {
        Ok(Ok(synth)) => Some(Box::new(Out { synth })),
        Ok(Err(e)) => failed(e),
        Err(_) => failed("the sound's thread stopped".into()),
    }
}
