//! MIDI on Windows (winmm): the sound, Windows' own General MIDI synthesizer (the MIDI mapper's: Microsoft GS
//! Wavetable Synth, which needs no file), and the MIDI keyboards, each listened to, their messages posted to the
//! app's hidden window (they come on a thread of winmm's).

use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MMSYSERR_NOERROR;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::sound::Synth;

/// (winmm's MIDI_MAPPER: the synthesizer the user picked, Windows' own by default)
const MIDI_MAPPER: u32 = u32::MAX;

struct Out(HMIDIOUT);
// (winmm's handle: used by the sound's thread alone)
unsafe impl Send for Out {}
impl Synth for Out {
    fn short(&mut self, m: [u8; 3]) {
        unsafe { midiOutShortMsg(self.0, m[0] as u32 | (m[1] as u32) << 8 | (m[2] as u32) << 16) };
    }
}
impl Drop for Out {
    fn drop(&mut self) { unsafe { let _ = midiOutReset(self.0); let _ = midiOutClose(self.0); } }
}

/// the MIDI mapper's synthesizer opened (None: there's no sound)
pub fn synth() -> Option<Box<dyn Synth>> {
    let mut h = HMIDIOUT::default();
    let r = unsafe { midiOutOpen(&mut h, MIDI_MAPPER, 0, 0, CALLBACK_NULL) };
    (r == MMSYSERR_NOERROR).then(|| Box::new(Out(h)) as Box<dyn Synth>)
}

static TO: AtomicIsize = AtomicIsize::new(0);
struct Inputs(Vec<HMIDIIN>);
unsafe impl Send for Inputs {}
static INPUTS: Mutex<Inputs> = Mutex::new(Inputs(Vec::new()));

const MIM_DATA: u32 = 0x3C3;
unsafe extern "system" fn taken(_h: HMIDIIN, msg: u32, _inst: usize, p1: usize, _p2: usize) {
    // (a channel's message: the clock, a sysex aren't the score's)
    if msg == MIM_DATA && (0x80..0xF0).contains(&(p1 & 0xFF)) {
        let _ = PostMessageW(HWND(TO.load(Ordering::Relaxed) as *mut _), super::WM_PLAYED, WPARAM(p1), LPARAM(0));
    }
}

/// Every keyboard there is now, listened to, its messages posted to `to`
pub fn listen(to: HWND) {
    TO.store(to.0 as isize, Ordering::Relaxed);
    let mut inputs = INPUTS.lock().unwrap_or_else(|e| e.into_inner());
    for i in 0..unsafe { midiInGetNumDevs() } {
        let mut h = HMIDIIN::default();
        let cb = taken as unsafe extern "system" fn(HMIDIIN, u32, usize, usize, usize) as usize;
        if unsafe { midiInOpen(&mut h, i, cb, 0, CALLBACK_FUNCTION) } == MMSYSERR_NOERROR {
            unsafe { let _ = midiInStart(h); }
            inputs.0.push(h);
        }
    }
}
pub fn stop() {
    let mut inputs = INPUTS.lock().unwrap_or_else(|e| e.into_inner());
    for h in inputs.0.drain(..) { unsafe { let _ = midiInStop(h); let _ = midiInClose(h); } }
}
