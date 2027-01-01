//! For the tests of the editor's edits: a score to edit, the notes and markings as they're kept and as they're drawn,
//! the palette. `both!`: a test run twice, with the notation lanes (the MIDI written by the instrument's profile, the
//! tests' Sample: as it is in use) and without them (the MIDI read as it is).
use super::draw::{glyph, Kind, Op};
use super::*;

thread_local! { static LANES: std::cell::Cell<bool> = const { std::cell::Cell::new(true) }; }
pub fn lanes() -> bool { LANES.get() }
pub fn in_both(test: impl Fn()) {
    let _one = alone();
    for on in [true, false] {
        LANES.set(on);
        eprintln!("(the notation lanes {})", if on { "on" } else { "off" });
        test();
    }
}
#[macro_export]
macro_rules! both { ($($(#[$a:meta])* fn $name:ident() $body:block)*) => { $($(#[$a])* #[test] fn $name() { common::edit::in_both(|| $body) })* } }
pub use both;

/// a session to edit in: its instruments on the Sample profile, but those with one of their own
pub fn edit(mut p: Project) -> Session {
    if lanes() { for t in &mut p.tracks { if !t.store.iter().any(|s| s.0 == "midi_profile") { t.store.push(("midi_profile".into(), "Sample".into())) } } }
    else if !p.settings.iter().any(|s| s.0 == "notation_lanes") { p = p.setting("notation_lanes", "0") }
    let s = Session::new(p);
    s.idle(1);
    s
}
/// ...a note's played tweaks kept apart from what's written, whatever their size (Link: Push)
pub fn edit_pushed(p: Project) -> Session { edit(p.setting("link", "push")) }

pub const SCALE: [i32; 8] = [72, 74, 76, 77, 79, 81, 83, 84];
/// a flute's 8 quarters, two bars, of a clip twice as long
pub fn scale() -> Project { flute(8.0, &quarters(0, &SCALE)) }
/// ...with controllers
pub fn scale_cc(ccs: &[C]) -> Project { let mut p = scale(); p.tracks[0].items[0].ccs = ccs.to_vec(); p }

/// the dynamic picker's key (Ctrl+E), its menus' others
pub const CTRL_A: i64 = 1;
pub const COPY: i64 = 3;
pub const CTRL_E: i64 = 5;
pub const PASTE: i64 = 22;
pub const CUT: i64 = 24;

/// Leland Text's letters for a dynamic
pub fn dynamic(d: &str) -> String { score_core::glyphs::dyn_text(d) }

impl Session {
    /// a key whose menu is picked from
    pub fn key_menu(&self, k: i64, pick: impl Into<Pick>) { self.win(|w| w.menu = pick.into()); self.keys(&[k]); self.win(|w| w.menu = Pick::None) }
    /// a head's menu (in reading order, from 0)
    pub fn note_menu(&self, i: usize, pick: impl Into<Pick>) { self.menu(self.heads()[i], pick) }
    /// heads selected: one clicked, another Shift+clicked
    pub fn pick(&self, i: usize) { self.click(self.heads()[i]) }
    pub fn pick_to(&self, i: usize, j: usize) { self.pick(i); self.click_with(self.heads()[j], LMB | SHIFT) }
    /// a place on a staff between two heads
    pub fn between(&self, i: usize, j: usize) -> P { let h = self.heads(); ((h[i].0 + h[j].0) / 2.0, h[i].1) }

    /// a track's notes as the MIDI has them, sorted: (start, end, pitch)
    pub fn played(&self, t: usize) -> Vec<(i64, i64, i32)> { let mut v: Vec<_> = self.notes_of(t).iter().map(|n| (n.s, n.e, n.p)).collect(); v.sort(); v }
    /// ...as the score reads them: what's written
    pub fn written(&self, t: usize) -> Vec<(i64, i64, i32)> {
        self.front();
        let r = ask(unsafe { score_ffi::ScoreCore_SourceInput(self.track(t).0, c"".as_ptr()) }, "ScoreCore_SourceInput");
        let mut v: Vec<_> = list(&r["input"]["notes"]).iter().map(|n| (num(&n["s"]).round() as i64, num(&n["e"]).round() as i64, num(&n["p"]) as i32)).collect();
        v.sort();
        v
    }
    /// a list a track keeps for the score, as the editor reads it ("clef_changes:clefs")
    pub fn track_list(&self, t: usize, what: &str) -> Vec<Value> { let w = c(what); list(&ask(unsafe { score_ffi::ScoreCore_TrackRead(self.track(t).0, w.as_ptr()) }, "ScoreCore_TrackRead")) }
    pub fn clefs(&self, t: usize) -> Vec<(i64, String)> { self.track_list(t, "clef_changes:clefs").iter().map(|c| (num(&c["tick"]) as i64, str_of(&c["clef"]))).collect() }
    /// its 8va, 8vb lines: from, to, which way
    pub fn ottavas(&self, t: usize) -> Vec<(i64, i64, i64)> { self.track_list(t, "ottavas:ottava").iter().map(|o| (num(&o["t1"]) as i64, num(&o["t2"]) as i64, num(&o["dir"]) as i64)).collect() }
    /// what sounds, and what's written, from a tick: (length, pitch)s
    pub fn midi_at(&self, s: i64) -> Vec<(i64, i32)> { of_start(self.played(0), s) }
    pub fn written_at(&self, s: i64) -> Vec<(i64, i32)> { of_start(self.written(0), s) }
    pub fn starts(&self, t: usize) -> Vec<i64> { self.played(t).iter().map(|n| n.0).collect() }
    pub fn pitches(&self, t: usize) -> Vec<i32> { self.played(t).iter().map(|n| n.2).collect() }
    /// the selected notes' starts
    pub fn selected(&self, t: usize) -> Vec<i64> { let mut v: Vec<i64> = self.notes_of(t).iter().filter(|n| n.sel).map(|n| n.s).collect(); v.sort(); v }
    /// a controller's events: (tick, value)
    pub fn lane(&self, t: usize, cc: i32) -> Vec<(i64, i32)> { let mut v: Vec<_> = self.ccs_of(t, cc).iter().map(|c| (c.t, c.v)).collect(); v.sort(); v }

    /// the score's own drawing (not the ribbon's, the palette's or what's over it)
    pub fn score_ops(&self) -> Vec<Op> { self.ops().into_iter().filter(|o| !o.over && o.x > 90.0 && o.y > 94.0).collect() }
    /// the dynamics drawn, from the left, and how many hairpin lines
    pub fn dynamics(&self) -> (Vec<String>, usize) {
        let ops = self.score_ops();
        let mut d: Vec<&Op> = ops.iter().filter(|o| o.is(Kind::Text) && o.face == "Leland Text").collect();
        d.sort_by(|a, b| a.x.total_cmp(&b.x));
        (d.iter().map(|o| o.s.clone()).collect(), self.hairpins().len())
    }
    /// a hairpin's two lines, each from end to end
    pub fn hairpins(&self) -> Vec<Op> { self.score_ops().into_iter().filter(|o| o.is(Kind::Line) && o.y != o.y2 && o.x != o.x2).collect() }
    /// "Ped." and its stars drawn: which, x, baseline
    pub fn pedals(&self) -> Vec<(String, f64, f64)> {
        let mut v: Vec<_> = self.score_ops().iter().filter(|o| o.is_music() && [glyph::PED, glyph::PED_UP].contains(&o.s.as_str())).map(|o| (o.s.clone(), o.x, o.base())).collect();
        v.sort_by(|a, b| a.1.total_cmp(&b.1));
        v
    }
    /// the boxes around selected bars
    pub fn boxes(&self) -> Vec<Op> { let sel = draw::colour("sel"); self.ops().into_iter().filter(|o| o.is(Kind::Frame) && o.coloured(sel) && near(o.c[3], 0.9)).collect() }
    /// a marking clicked, by what it is and its place among them
    pub fn click_mark(&self, kind: &str, i: usize) {
        let m = self.marks_of(kind);
        let m = m.get(i).unwrap_or_else(|| panic!("no {kind} {i}: {:?}", self.marks(json!({})).iter().map(|m| m["kind"].clone()).collect::<Vec<_>>()));
        self.click(self.mark_center(m));
    }
    /// a palette button, by its group (from 1), its row and column
    pub fn palette(&self, group: usize, row: usize, col: usize) {
        let y = 94.0 + 6.0 + [0.0, 7.0, 10.0, 16.0][group - 1] * 30.0 + (group - 1) as f64 * 13.0;
        self.click((if col == 1 { 20.5 } else { 58.5 }, y + (row - 1) as f64 * 30.0 + 13.0))
    }
    /// the heads drawn as selected
    pub fn heads_lit(&self) -> Vec<P> { let sel = draw::colour("sel"); self.score_ops().iter().filter(|o| o.is_head() && o.coloured(sel)).map(|o| o.center()).collect() }
    /// a glyph of the music drawn in the score, from the left
    pub fn glyphs_of(&self, g: &str) -> Vec<Op> { let mut v: Vec<Op> = self.score_ops().into_iter().filter(|o| o.is_music() && o.s == g).collect(); v.sort_by(|a, b| a.x.total_cmp(&b.x)); v }
    /// barlines, from the left (past the names)
    pub fn barlines(&self) -> Vec<f64> { barlines(&self.score_ops()) }
    /// slanted beams, slurs' and ties' curves: filled shapes
    pub fn shapes(&self) -> Vec<Op> { self.score_ops().into_iter().filter(|o| o.is(Kind::Tri)).collect() }
    /// a track's items moved in time: from a quarter on
    pub fn move_items(&self, t: usize, q: f64) { for i in self.h.items(self.track(t)).unwrap() { self.h.item_set(i.id, "D_POSITION", self.h.qn_time(q).unwrap()); } self.idle(4) }
    /// a staff space on the screen
    pub fn space(&self) -> f64 { num(&self.st()["sp"]) }
    /// a pitch's note-ons (1) and note-offs (0) in a clip's MIDI
    pub fn raw(&self, t: usize, i: usize, pitch: u8) -> Vec<(i64, i32)> {
        let raw = self.h.midi_raw(self.clips(t)[i]).unwrap();
        events(&raw).into_iter().filter(|e| e.2.len() == 3 && e.2[1] == pitch && [0x80, 0x90].contains(&(e.2[0] & 0xF0))).map(|e| (e.0, (e.2[0] & 0xF0 == 0x90 && e.2[2] > 0) as i32)).collect()
    }
}
/// a clip's MIDI edited elsewhere (the piano roll): one of its notes
impl Session {
    pub fn piano_roll(&self, t: usize, f: impl FnOnce(&mut Vec<N>)) { let mut v = notes_of(self.h, self.clips(t)[0]); f(&mut v); self.set_notes(t, 0, &v); self.idle(3) }
    /// what's written, with whether what plays differs from it: (start, length, pitch, differs)
    pub fn layered(&self, t: usize) -> Vec<(i64, i64, i32, bool)> {
        self.front();
        let r = ask(unsafe { score_ffi::ScoreCore_SourceNotes(self.track(t).0) }, "ScoreCore_SourceNotes");
        let int = |n: &Value, k: &str| num(&n[k]).round() as i64;
        let mut v: Vec<_> = list(&r).iter().map(|n| (int(n, "s"), int(n, "e") - int(n, "s"), int(n, "p") as i32, n["diff"] == true)).collect();
        v.sort();
        v
    }
    /// a track's slurs: on, off (-1: never)
    pub fn slurs(&self, t: usize) -> Vec<(i64, i64)> {
        let (mut out, mut open) = (vec![], None);
        for (at, v) in self.lane(t, 19) { match open { None if v != 0 => open = Some(at), Some(a) if v == 0 => { out.push((a, at)); open = None } _ => {} } }
        out.extend(open.map(|a| (a, -1)));
        out
    }
}
/// a glyph's character, by its name
pub fn char_of(name: &str) -> String { char::from_u32(score_core::glyphs::glyph(name).cp as u32).unwrap().to_string() }
impl Session {
    /// voice 2's notes: (tick, pitch)
    pub fn voice_2(&self, t: usize) -> Vec<(i64, i32)> { let mut v: Vec<_> = self.notes_of(t).iter().filter(|n| n.chan == 1).map(|n| (n.s, n.p)).collect(); v.sort(); v }
    /// the laid-out note of a pitch at a tick
    pub fn hit(&self, tick: i64, pitch: i32) -> Value { self.find(json!({})).into_iter().find(|h| h["ev"]["tick"] == tick && h["note"]["pitch"] == pitch).unwrap_or_else(|| panic!("no {pitch} at {tick}")) }
    /// the kind of the marking selected ("": none)
    pub fn picked(&self) -> String { let i = self.st()["sel_mark"].clone(); if i.is_null() { return String::new() } self.marks(json!({})).iter().find(|m| m["i"] == i).map_or(String::new(), |m| str_of(&m["kind"])) }
    /// a glyph drawn, clicked in its middle
    pub fn click_glyph(&self, o: &Op, name: &str) {
        let (m, u) = (score_core::glyphs::glyph(name), o.size / 4.0);
        self.click((o.x + (m.x0 + m.x1) / 2.0 * u, o.base() - (m.y0 + m.y1) / 2.0 * u));
    }
    pub fn last_undo(&self) -> String { self.undo().pop().unwrap_or_default() }
    /// the numbers over tuplets, the words in italics
    pub fn italics(&self) -> Vec<String> { let mut v: Vec<String> = self.score_ops().into_iter().filter(|o| o.is(Kind::Text) && o.italic).map(|o| o.s).collect(); v.sort(); v }
    /// slanted beams (no slur's pieces)
    pub fn beams(&self) -> usize { self.score_ops().iter().filter(|o| o.is(Kind::Tri) && o.pts.len() == 8).count() }
    pub fn flags(&self) -> usize { self.score_ops().iter().filter(|o| o.is_music() && [glyph::FLAG8_UP, glyph::FLAG8_DOWN].contains(&o.s.as_str())).count() }
}
pub fn barlines(ops: &[Op]) -> Vec<f64> { let mut v: Vec<f64> = ops.iter().filter(|o| o.is(Kind::Rect) && o.w <= 2.0 && o.h > 30.0 && o.x > 110.0).map(|o| o.x).collect(); v.sort_by(f64::total_cmp); v }
fn of_start(v: Vec<(i64, i64, i32)>, s: i64) -> Vec<(i64, i32)> { v.into_iter().filter(|n| n.0 == s).map(|n| (n.1 - n.0, n.2)).collect() }
/// a clip's raw MIDI, event by event: its tick, its flags, its bytes
pub fn events(raw: &[u8]) -> Vec<(i64, u8, Vec<u8>)> {
    let (mut at, mut t, mut out) = (0, 0i64, vec![]);
    while at + 9 <= raw.len() {
        let int = |i: usize| i32::from_le_bytes(raw[i..i + 4].try_into().unwrap());
        let (off, flag, n) = (int(at), raw[at + 4], int(at + 5) as usize);
        t += off as i64;
        out.push((t, flag, raw[at + 9..at + 9 + n].to_vec()));
        at += 9 + n;
    }
    out
}
/// ...put back together
pub fn raw_of(events: &[(i64, u8, Vec<u8>)]) -> Vec<u8> {
    let (mut t, mut out) = (0, vec![]);
    for (at, flag, msg) in events {
        out.extend(((at - t) as i32).to_le_bytes());
        out.push(*flag);
        out.extend((msg.len() as i32).to_le_bytes());
        out.extend(msg);
        t = *at;
    }
    out
}
