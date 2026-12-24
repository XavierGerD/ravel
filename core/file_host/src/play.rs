//! The project played: what to send and when, for whoever sends it (CoreMIDI, a plugin's host). `pull`
//! is asked again and again, a little ahead of what's heard, and gives each message its time on the
//! host's clock.

use std::collections::BTreeMap;

use crate::song::Song;

/// a message to send: when (seconds, Host::now's clock), the track it's for (its number, Host's handle)
#[derive(Clone, Debug, PartialEq)]
pub struct Out { pub at: f64, pub track: usize, pub msg: Vec<u8> }

/// seconds into the project, the track, the message, and when its note ends
struct Ev { t: f64, track: usize, msg: Vec<u8>, off: Option<(f64, Vec<u8>)> }

#[derive(Default)]
pub struct Player {
    pub on: bool,
    pub paused: Option<f64>,
    /// where playing was on the clock and in the project, each time it jumped
    anchors: Vec<(f64, f64)>,
    /// sent up to there (seconds into the project)
    sent: f64,
    /// the project's messages, as of its change `rev`
    list: Option<(i64, Vec<Ev>)>,
    /// the notes sounding: when they end (on the clock), their track, their note-off
    offs: Vec<(f64, usize, Vec<u8>)>,
    /// at a place in the project, playing goes on from another
    jump: Option<(f64, f64)>,
    out: Vec<Out>,
}

fn list(s: &Song) -> Vec<Ev> {
    let solo = s.tracks.iter().any(|t| t.value("I_SOLO") > 0.0);
    let mut out = Vec::new();
    for t in s.tracks.iter().filter(|t| t.value("B_MUTE") == 0.0 && (!solo || t.value("I_SOLO") > 0.0)) {
        let (track, snd) = (t.send.unwrap_or(t.id), s.sounding(t));
        for (q, msg) in snd.others { if msg[0] < 0xF0 { out.push((1, Ev { t: s.map.time(q), track, msg, off: None })) } }
        for (a, b, n) in snd.notes {
            out.push((2, Ev { t: s.map.time(a), track, msg: vec![0x90 | n.chan, n.pitch, n.vel], off: Some((s.map.time(b), vec![0x80 | n.chan, n.pitch, n.off])) }));
        }
    }
    out.sort_by(|a, b| a.1.t.total_cmp(&b.1.t).then(a.0.cmp(&b.0)));
    out.into_iter().map(|e| e.1).collect()
}

impl Player {
    /// where playing is at a time of the clock (seconds into the project)
    pub fn at(&self, now: f64) -> f64 {
        self.anchors.iter().rev().find(|a| a.0 <= now).or(self.anchors.first()).map_or(0.0, |a| a.1 + (now - a.0).max(0.0))
    }
    pub fn send(&mut self, m: Out) { self.out.push(m) }

    /// playing from `t`, at `now` on the clock
    pub fn start(&mut self, s: &Song, rev: i64, now: f64, t: f64) {
        self.quiet(now);
        self.anchors.clear();
        (self.on, self.paused, self.jump) = (true, None, None);
        self.list = Some((rev, list(s)));
        self.goto(now, t);
    }
    pub fn stop(&mut self, now: f64) {
        self.quiet(now);
        (self.on, self.paused, self.jump, self.list) = (false, None, None, None);
    }
    pub fn go_on_from(&mut self, at: f64, t: f64) { self.jump = Some((at.max(self.sent), t)) }
    /// what plays changed (a solo)
    pub fn relist(&mut self) { if let Some(l) = &mut self.list { l.0 = -1 } }
    pub fn no_jump(&mut self) { self.jump = None }
    pub fn goto_now(&mut self, now: f64, t: f64) { self.quiet(now); self.goto(now, t) }

    /// what sounds stops (after what was given ahead)
    fn quiet(&mut self, now: f64) {
        let ahead = self.anchors.last().map_or(now, |a| now.max(a.0 + self.sent - a.1));
        for (_, track, msg) in self.offs.drain(..) { self.out.push(Out { at: ahead, track, msg }) }
    }
    /// at `now`, playing goes on from `t`: the controllers, programs and bends as they are there first
    fn goto(&mut self, now: f64, t: f64) {
        self.anchors.push((now, t));
        if self.anchors.len() > 8 { self.anchors.remove(0); }
        self.sent = t;
        let mut last = BTreeMap::new();
        for e in self.list.iter().flat_map(|l| &l.1).take_while(|e| e.t < t - 1e-9) {
            if e.off.is_some() || matches!(e.msg[0] & 0xF0, 0xA0 | 0xD0) { continue }
            let which = if e.msg[0] & 0xF0 == 0xB0 { e.msg[1] } else { 0 };
            last.insert((e.track, e.msg[0] & 0xF0 != 0xC0, e.msg[0], which), e.msg.clone());
        }
        for ((track, ..), msg) in last { self.out.push(Out { at: now, track, msg }) }
    }

    /// what to send up to `ahead` seconds from now, in order. Playing ends where the last item does
    pub fn pull(&mut self, s: &Song, rev: i64, now: f64, ahead: f64) -> Vec<Out> {
        if self.on {
            if self.list.as_ref().is_none_or(|l| l.0 != rev) { self.list = Some((rev, list(s))) }
            let end = s.end();
            while let Some(&(clock, from)) = self.anchors.last() {
                let to = from + (now + ahead - clock);
                let jump = self.jump.filter(|j| j.0 <= to);
                let to = jump.map_or(to, |j| j.0).min(end.max(self.sent));
                let evs = &self.list.as_ref().expect("made above").1;
                for e in &evs[evs.partition_point(|e| e.t < self.sent - 1e-9)..] {
                    if e.t >= to - 1e-9 { break }
                    let at = |t: f64| clock + t - from;
                    self.out.push(Out { at: at(e.t).max(now), track: e.track, msg: e.msg.clone() });
                    if let Some((t, msg)) = &e.off { self.offs.push((at(*t), e.track, msg.clone())) }
                }
                self.sent = self.sent.max(to);
                let until = clock + to - from;
                let out = &mut self.out;
                self.offs.retain(|(at, track, msg)| { if *at <= until + 1e-9 { out.push(Out { at: at.max(now), track: *track, msg: msg.clone() }) } *at > until + 1e-9 });
                let Some((_, t)) = jump.filter(|j| self.sent >= j.0 - 1e-9) else { break };
                self.jump = None;
                self.quiet(until);
                self.goto(until, t);
            }
            if self.jump.is_none() && self.at(now) >= end { self.stop(now) }
        }
        let mut out = std::mem::take(&mut self.out);
        out.sort_by(|a, b| a.at.total_cmp(&b.at).then((a.msg[0] & 0xF0 != 0x80).cmp(&(b.msg[0] & 0xF0 != 0x80))));
        out
    }
}
