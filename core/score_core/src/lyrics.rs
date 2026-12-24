//! Lyrics (F27; docs/HOSTS.md phase 7 step 3, the actions' twelfth group; was Score Editor.lua's
//! PV.lyric_start, PV.lyric_load, PV.lyric_key, PV.lyric_end and PV.lyric_remove), as in Sibelius:
//! Ctrl+L on a selected note types its syllable, the letters added as they come; Space: the next
//! note, -: a hyphen and the next note (the word goes on), _: an extender and the next note,
//! Backspace: a letter back (on an empty syllable: the note before), Down and Up: the same note's in the
//! next verse and the one before (a new verse under the last), Esc or Enter: done (another
//! key: done, and that key as usual). Each syllable is kept with its staff's track as it's typed
//! (writes.rs), one undo step when it's done. The selected notes' syllables taken away are a step
//! too.

use score_host::{Clip, Host, Staged, Target, Track};
use serde_json::{json, Value};

use crate::desk::Edits;
use crate::keys::{KEY_DOWN, KEY_UP};
use crate::editor::Editor;
use crate::query;
use crate::track;
use crate::undo::TRACKS;
use crate::writes;

/// the syllable typed: its staff (its id: its track's GUID and its part of a grand staff), its
/// chord's tick, its verse (1: the first), its text (UTF-8), the hyphen and the extender after it, whether any was saved
#[derive(Clone, Debug, PartialEq)]
pub struct Lyric { pub staff: String, pub tick: i64, pub verse: i64, pub text: Vec<u8>, pub hyphen: bool, pub extend: bool, pub dirty: bool }

impl Editor {
    /// the syllable typed from now on (none: no more typing)
    pub(crate) fn put_lyric(&mut self, l: Option<Lyric>) {
        if self.lyric != l { self.lyric = l; self.version += 1 }
    }
}

/// what a key does to the syllable typed
#[derive(Clone, Debug, PartialEq)]
enum Key {
    /// typing is done
    Done,
    /// its text now
    Text(Vec<u8>),
    /// to the chord before
    Back,
    /// to the next chord, a hyphen or an extender after this one
    Next { hyphen: bool, extend: bool },
    /// to another verse's under the same chord (1: the next, -1: the one before)
    Verse(i64),
}

/// what key c (as REAPER gives it: a character, a key's name as a number, or 'u' << 24 + a character's
/// code) does (ctrl: Ctrl held) to a syllable of this text (none: it isn't the lyrics')
fn key(c: f64, ctrl: bool, text: &[u8]) -> Option<Key> {
    if c.fract() != 0.0 || !(0.0..1_979_711_488.0).contains(&c) { return None }
    let c = match c as i64 {
        KEY_UP => return Some(Key::Verse(-1)),
        KEY_DOWN => return Some(Key::Verse(1)),
        c @ 0..=255 => c,
        c if (0x75000000..0x75110000).contains(&c) => c - 0x75000000,
        _ => return None,                              // (F1, Left...)
    };
    Some(match c as u32 {
        27 | 13 => Key::Done,
        8 if text.is_empty() => Key::Back,
        8 => Key::Text(backspace(text)),
        32 => Key::Next { hyphen: false, extend: false },
        45 => Key::Next { hyphen: true, extend: false },
        95 => Key::Next { hyphen: false, extend: true },
        c if c > 32 && !ctrl => Key::Text([text, &utf8(c)].concat()),
        _ => return None,
    })
}

/// its last character off (UTF-8's continuation bytes with it; text not empty)
fn backspace(text: &[u8]) -> Vec<u8> {
    let start = text.iter().rposition(|c| c & 0xC0 != 0x80).unwrap_or(0);
    text[..start].to_vec()
}

/// c as UTF-8 (the surrogates too, as REAPER may give an emoji's halves)
fn utf8(c: u32) -> Vec<u8> {
    let tail = |shift: u32| 0x80 | (c >> shift & 0x3F) as u8;
    match c {
        0..=0x7F => vec![c as u8],
        0x80..=0x7FF => vec![0xC0 | (c >> 6) as u8, tail(0)],
        0x800..=0xFFFF => vec![0xE0 | (c >> 12) as u8, tail(6), tail(0)],
        _ => vec![0xF0 | (c >> 18) as u8, tail(12), tail(6), tail(0)],
    }
}

/// the syllable a staff's track keeps at tick in a verse (the last one there), to be typed on (none: empty)
fn kept(h: &dyn Host, track: Track, staff: &str, tick: i64, verse: i64, dirty: bool) -> Lyric {
    let l = track::lyrics(h, track).into_iter().rev().find(|l| l.tick == tick && l.verse == verse);
    let (text, hyphen, extend) = l.map_or_else(Default::default, |l| (l.text, l.hyphen, l.extend));
    Lyric { staff: staff.to_string(), tick, verse, text, hyphen, extend, dirty }
}

impl Edits<'_> {
    /// Ctrl+L: the first selected note's syllable typed from now on
    fn lyric_start(&mut self) -> Result<bool, String> {
        let takes = self.takes();
        let first = self.selected(&takes).into_iter().next();
        let head = first.and_then(|n| self.heads(&takes, std::slice::from_ref(&n)).get(&(n.t, n.index))?.first().copied());
        let at = head.and_then(|i| {
            let a = self.desk.act();
            let hit = a.lay.hits.get(i)?;
            Some((hit.staff, a.ids.get(hit.staff.checked_sub(1)?)?.clone(), a.staves[hit.ev.0].ev(hit.ev.1).tick))
        });
        let at = at.and_then(|(si, id, tick)| Some((self.staff(Some(si))?.track, si, id, tick)));
        let Some((track, si, id, tick)) = at else {
            self.desk.act().say("Lyrics: select the note to put a syllable under first.");
            return Ok(false)
        };
        let l = kept(self.desk.act().h, track, &id, tick, 1, false);
        self.lyric_at(&takes, si, l)?;
        Ok(false)
    }

    /// this syllable of staff si (1-based) typed from now on, its chord selected
    fn lyric_at(&mut self, takes: &[Clip], si: usize, l: Lyric) -> Result<(), String> {
        let (tick, verse) = (l.tick, l.verse);
        let names: Vec<(String, i64)> = {
            let a = self.desk.act();
            a.ed.put_lyric(Some(l));
            query::notes(a.lay, a.staves, &json!({ "ids": true, "starts": true, "staff": si, "t1": tick, "t2": tick + 1 })).into_iter()
                .filter_map(|i| query::note_id(a.lay, a.staves, i)).map(|id| (id.take.to_string(), id.index)).collect()
        };
        if !names.is_empty() {
            let refs = names.into_iter().map(|(t, i)| Ok((self.desk.take_named(&t).ok_or("lyrics: a note's take not found")?, i))).collect::<Result<Vec<_>, String>>()?;
            self.desk.select(takes, &refs);
            self.reselected();
        }
        self.desk.act().say(&format!("Lyrics, verse {verse}: type the syllable (Space: the next note, -: a hyphen, _: an extender, Down / Up: another verse, Esc: done)."));
        Ok(())
    }

    /// done: an undo step if any syllable was saved
    pub(crate) fn lyric_end(&mut self) {
        let mut a = self.desk.act();
        let dirty = a.ed.lyric.as_ref().is_some_and(|l| l.dirty);
        a.ed.put_lyric(None);
        if dirty { a.step("lyrics", TRACKS) }
    }

    /// a key while lyrics are typed (c, ctrl): the answer's mine says it was theirs; else they're done
    fn lyric_key(&mut self, op: &Value) -> Result<bool, String> {
        let c = op.get("c").and_then(Value::as_f64).ok_or("act: no key")?;
        let ctrl = op.get("ctrl").is_some_and(|v| v == true);
        let typed = {
            let a = self.desk.act();
            // (its staff, where the score shows it now)
            a.ed.lyric.clone().filter(|_| a.shown).and_then(|l| Some((a.ids.iter().position(|x| *x == l.staff)? + 1, l)))
        };
        let typed = typed.and_then(|(si, l)| Some((self.staff(Some(si))?.track, si, key(c, ctrl, &l.text)?, l)));
        self.answer.insert("mine".into(), json!(typed.is_some()));
        let Some((track, si, key, mut l)) = typed else { self.lyric_end(); return Ok(false) };
        let (save, to) = match key {
            Key::Done => { self.lyric_end(); return Ok(false) }
            Key::Text(t) => { l.text = t; (true, None) }
            Key::Verse(by) => {
                // (no further than a new verse under the last one written)
                let last = track::lyrics(self.desk.act().h, track).iter().map(|l| l.verse).max().unwrap_or(0);
                let verse = (l.verse + by).clamp(1, (last + 1).clamp(l.verse, track::MAX_VERSE.max(l.verse)));
                if verse != l.verse {
                    let takes = self.takes();
                    let l = kept(self.desk.act().h, track, &l.staff, l.tick, verse, l.dirty);
                    self.lyric_at(&takes, si, l)?;
                }
                return Ok(false)
            }
            Key::Back => (false, Some(-1)),
            Key::Next { hyphen, extend } => { (l.hyphen, l.extend) = (hyphen, extend); (!l.text.is_empty(), Some(1)) }
        };
        let next = {
            let mut a = self.desk.act();
            if save {
                l.dirty = true;
                let plan = writes::set_lyric(a.h, track, l.tick as f64, l.verse, &l.text, l.hyphen, l.extend);
                a.write_track_as(track, &plan, true);          // (one step once they're done: lyric_end)
            }
            a.ed.put_lyric(Some(l.clone()));
            // (the chords drawn on the staff)
            let ticks = query::notes(a.lay, a.staves, &json!({ "shown": si })).into_iter().map(|i| { let (s, r) = a.lay.hits[i].ev; a.staves[s].ev(r).tick });
            match to {
                Some(1) => ticks.filter(|&t| t > l.tick).min(),
                Some(_) => ticks.filter(|&t| t < l.tick).max(),
                None => None,
            }
        };
        match (to, next) {
            (Some(_), Some(tick)) => {
                let takes = self.takes();
                let l = kept(self.desk.act().h, track, &l.staff, tick, l.verse, l.dirty);
                self.lyric_at(&takes, si, l)?;
            }
            (Some(1), None) => self.lyric_end(),
            _ => {}
        }
        Ok(save)
    }

    /// the selected notes' syllables taken away, every verse's
    fn lyric_remove(&mut self) -> Result<bool, String> {
        let takes = self.takes();
        let notes = self.selected(&takes);
        let heads = self.heads(&takes, &notes);
        let tracks = self.staff_tracks();
        let mut a = self.desk.act();
        let at: Vec<(Track, i64)> = notes.iter().filter_map(|n| {
            let hit = a.lay.hits.get(*heads.get(&(n.t, n.index))?.first()?)?;
            Some(((*tracks.get(hit.staff.checked_sub(1)?)?)?, a.staves[hit.ev.0].ev(hit.ev.1).tick))
        }).collect();
        if at.is_empty() { return Ok(false) }
        let st = Staged::new(a.h);
        for (track, tick) in at {
            for l in track::lyrics(&st, track).into_iter().filter(|l| l.tick == tick) {
                for w in writes::set_lyric(&st, track, tick as f64, l.verse, b"", false, false).writes { st.stage(Target::Track(track), &format!("ScoreEditor.{}", w.key), w.value) }
            }
        }
        a.write_staged(st);
        a.step("remove lyrics", TRACKS);
        Ok(true)
    }

    /// an act of this file's by its name (None: not one of them): whether the score is to be read
    /// again
    pub(crate) fn lyric_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        Some(match act {
            "lyric_start" => self.lyric_start(),
            "lyric_key" => self.lyric_key(op),
            "lyric_remove" => self.lyric_remove(),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_off() {
        assert_eq!(backspace(b"abc"), b"ab");
        assert_eq!(backspace("né".as_bytes()), b"n");
        assert_eq!(backspace("€".as_bytes()), b"");
        assert_eq!(backspace(b"a\x80\x80"), b"");      // (continuation bytes: back to the start)
        assert_eq!(backspace(b"\x80\x80"), b"");
        assert_eq!(backspace(b"ab\xC3"), b"ab");
    }

    #[test]
    fn characters_as_they_are_kept() {
        assert_eq!(utf8(0x41), b"A");
        assert_eq!(utf8(0xE9), "é".as_bytes());
        assert_eq!(utf8(0x20AC), "€".as_bytes());
        assert_eq!(utf8(0x1F600), "😀".as_bytes());
        assert_eq!(utf8(0xD800), b"\xED\xA0\x80");
    }

    #[test]
    fn keys() {
        let k = |c: i64, text: &str, ctrl: bool| key(c as f64, ctrl, text.as_bytes());
        assert_eq!(k(108, "", false), Some(Key::Text(b"l".to_vec())));
        assert_eq!(k(233, "l", false), Some(Key::Text("lé".as_bytes().to_vec())));
        assert_eq!(k(8, "la", false), Some(Key::Text(b"l".to_vec())));
        assert_eq!(k(8, "", false), Some(Key::Back));
        assert_eq!(k(32, "la", false), Some(Key::Next { hyphen: false, extend: false }));
        assert_eq!(k(45, "la", false), Some(Key::Next { hyphen: true, extend: false }));
        assert_eq!(k(95, "la", false), Some(Key::Next { hyphen: false, extend: true }));
        assert_eq!((k(27, "la", false), k(13, "", false)), (Some(Key::Done), Some(Key::Done)));
        // (not theirs: Ctrl and a character, Ctrl+L, an arrow, the window closed)
        assert_eq!([k(97, "l", true), k(12, "l", false), k(1_818_584_692, "l", false), k(-1, "l", false)], [None, None, None, None]);
        // (another verse; F1 no character, one past Latin-1 as REAPER gives it)
        assert_eq!((k(KEY_DOWN, "la", false), k(KEY_UP, "", false)), (Some(Key::Verse(1)), Some(Key::Verse(-1))));
        assert_eq!((k(0x6631, "l", false), k(0x75000000 + 0x20AC, "l", false)), (None, Some(Key::Text("l€".as_bytes().to_vec()))));
    }
}
