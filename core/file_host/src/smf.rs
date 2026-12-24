//! Standard MIDI files, read and written: their tracks as events at ticks, each a whole message (a
//! channel's: its status and data; 0xF0 or 0xF7 and a sysex's bytes; 0xFF, a meta event's type, its
//! bytes). What the messages mean is import.rs's.

#[derive(Clone, Debug, PartialEq)]
pub struct Event { pub tick: i64, pub msg: Vec<u8> }

#[derive(Clone, Debug, PartialEq)]
pub struct Smf { pub format: u16, /** ticks a quarter note */ pub div: u16, pub tracks: Vec<Vec<Event>> }

struct Read<'a> { b: &'a [u8], at: usize }
impl<'a> Read<'a> {
    fn byte(&mut self) -> Option<u8> { let v = *self.b.get(self.at)?; self.at += 1; Some(v) }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let v = self.b.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(v)
    }
    fn number(&mut self) -> Option<usize> {
        let mut n = 0;
        for _ in 0..4 {
            let b = self.byte()?;
            n = n << 7 | (b & 0x7F) as usize;
            if b & 0x80 == 0 { return Some(n) }
        }
        None
    }
}

/// how many data bytes a channel message has
pub fn data_len(status: u8) -> usize { if matches!(status & 0xF0, 0xC0 | 0xD0) { 1 } else { 2 } }

/// a track's events, up to its end or what can't be read (whether it ended as it should)
fn track(b: &[u8]) -> (Vec<Event>, bool) {
    let (mut r, mut out, mut tick, mut running) = (Read { b, at: 0 }, Vec::new(), 0i64, 0u8);
    let mut next = |r: &mut Read| -> Option<Option<Event>> {
        tick += r.number()? as i64;
        let first = r.byte()?;
        let mut msg = Vec::new();
        match first {
            0xFF => {
                let kind = r.byte()?;
                let n = r.number()?;
                let data = r.take(n)?;
                if kind == 0x2F { return Some(None) }
                msg.extend([0xFF, kind]);
                msg.extend(data);
            }
            0xF0 | 0xF7 => {
                let n = r.number()?;
                msg.push(first);
                msg.extend(r.take(n)?);
                running = 0;
            }
            0xF1.. => return None,
            _ => {
                let status = if first >= 0x80 { running = first; first } else { r.at -= 1; running };
                if status < 0x80 { return None }
                msg.push(status);
                msg.extend(r.take(data_len(status))?);
                if msg[1..].iter().any(|d| d & 0x80 != 0) { return None }
            }
        }
        Some(Some(Event { tick, msg }))
    };
    loop {
        match next(&mut r) {
            Some(Some(e)) => out.push(e),
            Some(None) => return (out, true),
            None => return (out, r.at >= b.len()),       // (no end marked: as good as one at the end)
        }
    }
}

/// a file read, and whether some of a track couldn't be (what came before it is there)
pub fn read(b: &[u8]) -> Result<(Smf, bool), String> {
    let mut r = Read { b, at: 0 };
    let bad = || "this isn't a MIDI file".to_string();
    if r.take(4) != Some(b"MThd") { return Err(bad()) }
    let word = |b: &[u8]| u16::from_be_bytes([b[0], b[1]]);
    let size = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
    let n = size(r.take(4).ok_or_else(bad)?);
    let head = r.take(n).filter(|h| h.len() >= 6).ok_or_else(bad)?;
    let (format, div) = (word(head), word(&head[4..]));
    if div & 0x8000 != 0 { return Err("this MIDI file counts in SMPTE frames, not in beats: it has no bars to show".into()) }
    if div == 0 || format > 2 { return Err(bad()) }
    if format == 2 { return Err("this MIDI file holds separate patterns (format 2), not one piece".into()) }
    let (mut tracks, mut whole) = (Vec::new(), true);
    while let (Some(kind), Some(n)) = (r.take(4), r.take(4)) {
        let left = &b[r.at..];
        let n = size(n);
        if n > left.len() { whole = false }
        let body = &left[..n.min(left.len())];
        r.at += body.len();
        if kind == b"MTrk" {
            let (t, ok) = track(body);
            whole &= ok;
            tracks.push(t);
        }
    }
    if tracks.is_empty() { return Err("this MIDI file has no tracks".into()) }
    Ok((Smf { format, div, tracks }, !whole))
}

fn number(out: &mut Vec<u8>, n: usize) {
    for k in (1..4).rev() { if n >> (7 * k) != 0 { out.push((n >> (7 * k) & 0x7F) as u8 | 0x80) } }
    out.push((n & 0x7F) as u8);
}

/// a file written (each track's events in order)
pub fn write(f: &Smf) -> Vec<u8> {
    let mut out = b"MThd\0\0\0\x06".to_vec();
    for v in [f.format, f.tracks.len() as u16, f.div] { out.extend(v.to_be_bytes()) }
    for t in &f.tracks {
        let (mut b, mut last) = (Vec::new(), 0);
        for e in t {
            let tick = e.tick.max(last);
            number(&mut b, (tick - last).min(0x0FFF_FFFF) as usize);
            last = tick;
            match e.msg[0] {
                0xFF => { b.extend(&e.msg[..2]); number(&mut b, e.msg.len() - 2); b.extend(&e.msg[2..]) }
                0xF0.. => { b.push(e.msg[0]); number(&mut b, e.msg.len() - 1); b.extend(&e.msg[1..]) }
                _ => b.extend(&e.msg),
            }
        }
        b.extend([0, 0xFF, 0x2F, 0]);
        out.extend(b"MTrk");
        out.extend((b.len() as u32).to_be_bytes());
        out.extend(b);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ev(tick: i64, msg: &[u8]) -> Event { Event { tick, msg: msg.to_vec() } }

    #[test]
    fn written_and_read_back() {
        let long = [&[0xF0][..], &[1; 200], &[0xF7]].concat();
        let f = Smf { format: 1, div: 960, tracks: vec![
            vec![ev(0, &[0xFF, 0x51, 7, 0xA1, 0x20]), ev(20_000_000, &[0xFF, 6, b'x'])],
            vec![ev(0, &[0xC3, 5]), ev(127, &[0x93, 60, 90]), ev(128, &[0x83, 60, 64]), ev(16384, &long)] ] };
        assert_eq!(read(&write(&f)).unwrap(), (f, false));
    }

    #[test]
    fn running_status_and_files_cut_short() {
        let file = |body: &[u8], n: u32| [b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk", &n.to_be_bytes()[..], body].concat();
        let body = [0, 0x90, 60, 90, 10, 60, 0, 0, 0xFF, 0x2F, 0];
        let (f, cut) = read(&file(&body, body.len() as u32)).unwrap();
        assert_eq!((f.tracks[0].clone(), cut), (vec![ev(0, &[0x90, 60, 90]), ev(10, &[0x90, 60, 0])], false));
        let (f, cut) = read(&file(&body[..6], 500)).unwrap();
        assert_eq!((f.tracks[0].len(), cut), (1, true), "what there is of it");
        assert!(read(b"RIFF").is_err() && read(b"MThd").is_err() && read(b"").is_err());
        // (whatever the bytes, no panic)
        let whole = file(&body, body.len() as u32);
        for i in 0..whole.len() { for v in [0, 0x7F, 0x80, 0xFF] { let mut b = whole.clone(); b[i] = v; let _ = read(&b); let _ = read(&b[..i]); } }
    }
}
