//! The markings put on the selected notes
//! (was edit.lua's E.articulate, E.apply_state, E.length_text, E.add_custom_mark, E.toggle_slur,
//! E.toggle_pedal, E.set_dynamic, E.dynamic_at, E.hairpin, E.hairpin_at, E.set_hairpin_text,
//! E.set_ornament, E.set_trill_line and E.add_grace, and Score Editor.lua's PV.dynamic, PV.hairpin,
//! PV.dyn_target, PV.set_text_pin, PV.neighbours and apply_custom_entry): articulations, techniques,
//! texts, slurs, the pedal, dynamics and hairpins, ornaments, trill lines, grace notes. A dynamic or
//! a hairpin goes along a note too: at a place chosen in a staff's dynamics row, or on a tied note's
//! later piece selected on its own. Through desk.rs, on the score laid out now; actions.rs calls
//! them by their names. The edits themselves are those of edits/cc.rs, retime.rs and dynamics.rs.

use std::collections::HashMap;

use score_host::{Clip, Host, Track};
use serde_json::Value;

use crate::actions::{int, need, text};
use crate::desk::{Edits, SLUR_OVERLAP};
use crate::edits::{self, cc, dynamics, retime, Env, Out, PerNote};
use crate::input::{custom_effect, text_lanes};
use crate::model::{fingered_to, EvRef};
use crate::codes;
use crate::press_view::Held;
use crate::selection::Row;
use crate::track::Num;

/// where a dynamic or a hairpin goes when it isn't on the selected notes' starts: a staff (1-based), a
/// tick, or two, and the voice
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot { staff: usize, from: f64, to: f64, voice: i64 }

/// a note's neighbours in a key, as an ornament plays them: semitones up and down, 1 to 3
pub(crate) fn neighbours(pitch: i64, fifths: i64) -> (i64, i64) {
    let step = |by| (edits::pitch_after_steps(pitch, by, fifths) - pitch) * by;
    (step(1).clamp(1, 3), step(-1).clamp(1, 3))
}

/// the grand staff's part a take's notes are all on (none: on neither, or on both)
fn one_part(parts: impl IntoIterator<Item = Option<i64>>) -> Option<i64> {
    let (mut upper, mut lower) = (false, false);
    for p in parts { match p { Some(1) => upper = true, Some(2) => lower = true, _ => {} } }
    match (upper, lower) { (true, false) => Some(1), (false, true) => Some(2), _ => None }
}

/// a toggle's answer: it took away what was there
fn took_off(out: Option<&Out>) -> bool { out.is_some_and(|o| o.off) }

/// CC states given as [[cc, value]...]
fn states(op: &Value) -> Result<Vec<(i32, i32)>, String> {
    let list = op.get("states").and_then(Value::as_array).ok_or("act: no states")?;
    list.iter().map(|e| Some((e.get(0)?.as_f64()? as i32, e.get(1)?.as_f64()? as i32))).collect::<Option<_>>().ok_or("act: a state without its CC or value".into())
}

impl Edits<'_> {
    /// articulations on the selected notes only: each run of them given the CC states, the lane as it
    /// was after the run
    fn articulate(&mut self, name: &str, takes: &[Clip], states: &[(i32, i32)]) -> Result<(), String> {
        self.undo(name, |d| d.edit(takes, &[], |h, env, _| cc::articulate(h, env, takes, states))).map(|_| ())
    }
    /// a tremolo on the selected notes: 1 to 3 strokes on each (0: none), 4 to 6: fingered, 1 to 3 strokes
    /// between each selected chord and the next one selected (one chord selected: and the one after it),
    /// kept on the first of the two
    fn tremolo(&mut self, name: &str, value: i32) -> Result<bool, String> {
        const LANE: i32 = codes::CC_TREMOLO as i32;
        self.on_notes(|d, takes, notes| {
            let heads = d.heads(takes, notes);
            // (a chord's notes by their takes' names and their places there)
            type Names = Vec<(String, i64)>;
            let (firsts, seconds): (Names, Names) = {
                let a = d.desk.act();
                let mut at: Vec<_> = heads.values().flatten().map(|&i| a.lay.hits[i].ev).collect();
                at.sort_by_key(|(si, r)| (*si, a.staves[*si].ev(*r).voice, r.mi, r.ei));
                at.dedup();
                let names = |si: usize, r: EvRef| a.staves[si].ev(r).notes.iter().filter_map(|n| n.id.as_ref()).map(|id| (id.take.to_string(), id.index)).collect::<Names>();
                let (mut firsts, mut seconds, mut done) = (Names::new(), Names::new(), None);
                for &(si, r) in &at {
                    if value > 3 {
                        if done == Some((si, r)) { continue }
                        let Some(ei) = fingered_to(&a.staves[si].measures[r.mi].events, r.ei) else { continue };
                        let to = EvRef { ei, ..r };
                        if at.len() > 1 && !at.contains(&(si, to)) { continue }
                        firsts.extend(names(si, r));
                        seconds.extend(names(si, to));
                        done = Some((si, to));
                    } else if a.staves[si].ev(r).fingered == 2 {   // (the second of a fingered one: it ends)
                        firsts.extend(names(si, EvRef { ei: r.ei - 1, ..r }));
                    }
                }
                (firsts, seconds)
            };
            if value > 3 && firsts.is_empty() {
                d.desk.act().say("Fingered tremolo: select two notes of the same length, one after the other in a bar (8ths to half notes, not tied or in a tuplet).");
                return Ok(())
            }
            let mut refs = |names: Names| names.into_iter().map(|(t, i)| Ok((d.desk.take_named(&t).ok_or("tremolo: a note's take not found")?, i))).collect::<Result<Vec<_>, String>>();
            let (firsts, seconds) = (refs(firsts)?, refs(seconds)?);
            let own: Vec<(Clip, i64)> = notes.iter().map(|n| (takes[n.t], n.index as i64)).collect();
            d.undo(name, |d| {
                let mut on = |notes: &[(Clip, i64)], value: i32| {
                    if notes.is_empty() { return Ok(()) }
                    d.desk.select(takes, notes);
                    d.edit(takes, &[], |h, env, _| cc::articulate(h, env, takes, &[(LANE, value)])).map(|_| ())
                };
                if value > 3 { on(&seconds, 0)?; on(&firsts, value)? } else { on(&firsts, 0)?; on(&own, value)? }
                d.desk.select(takes, &own);
                Ok(())
            }).map(|_| ())
        })
    }
    /// a technique, a mute, a vibrato from the selected notes on; notes let ring sound on, or stop
    /// again
    fn state(&mut self, name: &str, takes: &[Clip], notes: &[Row], cc: i32, value: i32) -> Result<(), String> {
        let mut own: Vec<Clip> = Vec::new();
        for n in notes { if !own.contains(&takes[n.t]) { own.push(takes[n.t]) } }
        self.undo(name, |d| {
            d.edit(takes, &[], |h, env, v2| cc::apply_state(h, env, takes, cc, value, v2))?;
            if cc as i64 == codes::CC_RING {
                let meant = d.meant_lengths(&own);
                d.edit(&own, &[], |h, env, v2| retime::retime(h, env, &own, "sr", &meant, SLUR_OVERLAP, v2))?;
            }
            Ok(())
        })
    }
    /// a text on the selected notes of each take (class: a fingering, a rehearsal mark...)
    fn text_mark(&mut self, takes: &[Clip], text: &str, effect: Option<&str>, class: Option<&str>) -> Result<(), String> {
        let (effect, bytes) = (effect.map(str::as_bytes), class.map(str::as_bytes));
        self.undo(&format!("{} marking {text}", class.unwrap_or("custom")), |d| {
            d.edit(takes, &[], |h, env, _| cc::custom_mark(h, env, takes, text.as_bytes(), effect, bytes))
        }).map(|_| ())
    }
    /// a tempo in words (Allegro): one, at the first selected note (the top staff's, of notes at one time),
    /// the tempo text there before it replaced. Drawn only: the tempo is the project's
    fn tempo_text(&mut self, text: &str) -> Result<bool, String> {
        self.on_notes(|d, takes, notes| {
            let Some(first) = notes.iter().min_by(|a, b| a.qs.total_cmp(&b.qs).then(a.t.cmp(&b.t))) else { return Ok(()) };
            let (clip, ppq, pitch) = (takes[first.t], first.s, first.pitch);
            d.undo(&format!("tempo marking {text}"), |d| {
                d.edit(&[clip], &[], |h, _, _| cc::tempo_text(h, clip, ppq, pitch, text.as_bytes()))
            }).map(|_| ())
        })
    }
    /// a marking of the project's dictionary: what it plays, then its text; a staccato or a legato
    /// text on the first note of each take, the notes from there on played as it says
    fn custom(&mut self, text: &str, effect: &str) -> Result<bool, String> {
        let plays = custom_effect(effect).ok_or_else(|| format!("act: no effect {effect:?}"))?;
        self.on_notes(|d, takes, notes| {
            if !text_lanes(effect).is_empty() {
                return d.undo(&format!("marking {text}"), |d| {
                    d.edit(takes, &[], |h, env, v2| cc::lane_text(h, env, takes, text.as_bytes(), effect.as_bytes(), v2))
                }).map(|_| ());
            }
            d.undo(&format!("custom marking {text}"), |d| {
                match plays {
                    (_, _, Some(name)) => d.dynamic_on(name, takes, notes)?,
                    (Some(cc @ (15 | 24 | 25)), Some(v), _) => d.articulate(text, takes, &[(cc as i32, v as i32)])?,
                    (Some(cc), Some(v), _) => d.state(text, takes, notes, cc as i32, v as i32)?,
                    _ => {}
                }
                // (a tremolo's repeat selected, played again by that: no note to write it on any more)
                d.retime()?;
                d.text_mark(takes, text, Some(effect), None)
            })
        })
    }

    /// these tracks' dynamics as an edit takes them (dynamics.rs), a keyboard's other hands' too
    fn dyn_edit(&mut self, tracks: &[Track]) -> dynamics::DynEdit {
        let hands = self.hands(tracks);
        let own: Vec<(Track, Vec<Track>)> = tracks.iter().copied().zip(hands).collect();
        let mut e = dynamics::DynEdit::new(self.desk.act().h, &own);
        let vel = e.takes.iter().map(|&t| self.desk.follows_velocity(t)).collect();
        e.ctx.follow(vel);
        e
    }
    /// ...of the tracks shown; each take's written on the staff its selected notes are on
    fn dyn_shown(&mut self, takes: &[Clip], notes: &[Row]) -> dynamics::DynEdit {
        let tracks = self.desk.tracks();
        let mut e = self.dyn_edit(&tracks);
        let at = self.places(takes, notes);
        let staves = &self.desk.act().lay.staves;
        let mut parts: HashMap<Clip, Vec<Option<i64>>> = HashMap::new();
        for ((t, _), p) in at { parts.entry(takes[t]).or_default().push(p.staff.checked_sub(1).and_then(|i| staves.get(i)?.grand_part)) }
        let owner = e.takes[..e.own].iter().map(|t| Some(one_part(parts.remove(t)?)?.to_string())).collect();
        e.ctx.written_on(owner);
        e
    }
    /// a dynamic at each take's first selected note
    fn dynamic_on(&mut self, name: &str, takes: &[Clip], notes: &[Row]) -> Result<(), String> {
        let (value, fp) = level(name)?;
        let e = self.dyn_shown(takes, notes);
        self.undo(&format!("dynamic {name}"), |d| {
            d.edit(&e.takes, &e.tracks, |h, env, v2| dynamics::set_dynamic(h, env, &e.ctx, &e.takes, &e.tracks, e.own, value, fp, v2))
        }).map(|_| ())
    }

    /// where a dynamic or a hairpin goes when it isn't on the selected notes' starts: the place or
    /// the span chosen in a dynamics row (while no notes are selected), else a tied note's later
    /// piece selected on its own, from its notehead to where it ends (its first piece: the whole
    /// note's)
    fn spot(&mut self, takes: &[Clip], notes: &[Row]) -> Result<Option<Spot>, String> {
        if notes.is_empty() {
            let d = self.desk.act().ed.others.dyn_span.as_ref();
            return Ok(d.map(|d| Spot { staff: d.staff as usize, from: d.t1, to: d.t2, voice: d.voice.map_or(1, |v| v as i64) }))
        }
        let Some(p) = self.piece(takes)?.filter(|p| p.from > p.first) else { return Ok(None) };
        let heads = self.heads(takes, notes).into_values().next().unwrap_or_default();
        let a = self.desk.act();
        Ok(heads.iter().find_map(|&i| {
            let hit = &a.lay.hits[i];
            let ev = a.staves[hit.ev.0].ev(hit.ev.1);
            (ev.tick as f64 == p.from).then(|| Spot { staff: hit.staff, from: p.from, to: p.to, voice: ev.voice.unwrap_or(1) })
        }))
    }
    /// an edit of a staff's dynamics at a spot of it, in a step of its own
    fn along(&mut self, name: &str, at: Spot, f: impl Fn(&dyn Host, &mut dyn Env, &dynamics::DynEdit, bool) -> Result<Out, String>) -> Result<(), String> {
        let Some(s) = self.staff(Some(at.staff)) else { return Ok(()) };
        let mut e = self.dyn_edit(&[s.track]);
        if e.own == 0 { self.desk.act().say("There is no MIDI item on this staff to write it in."); return Ok(()) }
        e.ctx.written_on(vec![s.part_text(); e.own]);
        self.use_voice(at.voice);
        self.undo(name, |d| d.edit(&e.takes, &e.tracks, |h, env, v2| f(h, env, &e, v2))).map(|_| ())
    }

    /// a dynamic at its spot, else on the selected notes (sfz: always; an accent, with its text)
    fn dynamic(&mut self, name: &str) -> Result<bool, String> {
        if name == "sfz" {
            return self.on_notes(|d, takes, _| d.undo("sfz", |d| {
                d.edit(takes, &[], |h, env, _| cc::articulate(h, env, takes, &[(codes::CC_ACCENT as i32, 8)]))?;
                d.edit(takes, &[], |h, env, _| cc::custom_mark(h, env, takes, b"sfz", Some(b"sfz"), None))
            }).map(|_| ()))
        }
        let (value, fp) = level(name)?;
        if !self.desk.act().shown { return Ok(false) }
        self.guarded(|d| {
            let takes = d.takes();
            let notes = d.selected(&takes);
            match d.spot(&takes, &notes)? {
                Some(at) => d.along(&format!("dynamic {name}"), at, |h, env, e, v2| {
                    dynamics::dynamic_at(h, env, &e.ctx, &e.takes, &e.tracks, e.own, at.from, value, fp, v2)
                }),
                None if notes.is_empty() => Ok(()),
                None => d.dynamic_on(name, &takes, &notes),
            }
        })?;
        Ok(true)
    }
    /// a hairpin (dir 1 crescendo, -1 diminuendo; words: written as text) over its spot's span, else
    /// over the selected notes
    fn hairpin(&mut self, dir: i32, words: bool) -> Result<bool, String> {
        if !self.desk.act().shown { return Ok(false) }
        let name = if dir > 0 { "crescendo" } else { "diminuendo" };
        self.guarded(|d| {
            let takes = d.takes();
            let notes = d.selected(&takes);
            match d.spot(&takes, &notes)? {
                Some(at) if at.to <= at.from => {
                    d.desk.act().say("Hairpin: drag along the dynamics row.");
                    Ok(())
                }
                Some(at) => d.along(name, at, |h, env, e, v2| {
                    dynamics::hairpin_at(h, env, &e.ctx, &e.takes, &e.tracks, e.own, at.from, at.to, dir, words, v2)
                }),
                None if notes.is_empty() => Ok(()),
                None => {
                    let e = d.dyn_shown(&takes, &notes);
                    d.undo(name, |d| d.edit(&e.takes, &e.tracks, |h, env, v2| {
                        dynamics::hairpin(h, env, &e.ctx, &e.takes, &e.tracks, e.own, dir, words, v2)
                    })).map(|_| ())
                }
            }
        })?;
        Ok(true)
    }
    /// the hairpin at place i of the layout's markings (1-based) written as text (on: played on to the
    /// next dynamic marking then) or as a wedge again
    pub(crate) fn hairpin_text(&mut self, i: usize, on: bool) -> Result<bool, String> {
        let a = self.desk.act();
        let Some(m) = Held::of(a.lay, a.staves, i).filter(|m| a.shown && m.rec.kind == "pin") else { return Ok(false) };
        let (Some(s), Some(tick)) = (self.staff(m.rec.staff), m.rec.tick) else { return Ok(false) };
        let dir = if m.rec.label.as_deref() == Some("crescendo") { 1 } else { -1 };
        self.guarded(|d| {
            d.use_voice(m.voice);
            let e = d.mark_edit(&s, &m, None);
            d.undo(if on { "hairpin as text" } else { "hairpin as a wedge" }, |d| d.edit(&e.takes, &e.tracks, |h, env, v2| {
                dynamics::set_hairpin_text(h, env, &e.ctx, &e.takes, &e.tracks, 0, tick, on, e.mark.cc, dir, &e.mark.hands, v2)
            })).map(|_| ())
        })?;
        Ok(true)
    }

    /// the selected notes slurred, or no more where they all are
    fn slur(&mut self) -> Result<bool, String> {
        self.on_notes(|d, takes, _| d.undo_as(|out| if took_off(out) { "remove slur" } else { "slur" }.into(), |d| {
            let meant = d.meant_lengths(takes);
            d.edit(takes, &[], |h, env, v2| retime::toggle_slur(h, env, takes, &meant, SLUR_OVERLAP, v2))
        }).map(|_| ()))
    }
    /// the pedal down over the selected notes, or up again where they all have it
    fn pedal(&mut self) -> Result<bool, String> {
        self.on_notes(|d, _, _| {
            let tracks = d.desk.tracks();
            let e = d.dyn_edit(&tracks);
            d.undo_as(|out| if took_off(out) { "remove pedal" } else { "pedal" }.into(), |d| {
                d.edit(&e.takes, &e.tracks, |h, env, v2| dynamics::toggle_pedal(h, env, &e.ctx, &e.takes, e.own, v2))
            }).map(|_| ())
        })
    }

    /// the selected notes' chords given an ornament (none: taken away), its neighbours in the key at
    /// each note
    fn ornament(&mut self, kind: Option<&str>) -> Result<bool, String> {
        self.on_notes(|d, takes, notes| {
            let nb = kind.map(|_| {
                let keys = d.keys(takes, notes);
                let of = |up: bool| -> PerNote {
                    notes.iter().map(|n| {
                        let k = (n.t, n.index);
                        let (u, d) = neighbours(n.pitch as i64, keys.get(&k).copied().flatten().unwrap_or(0.0) as i64);
                        (k, Some(if up { u } else { d } as f64))
                    }).collect()
                };
                (of(true), of(false))
            });
            d.undo(if kind.is_some() { "ornament" } else { "remove ornament" }, |d| {
                d.edit(takes, &[], |h, env, _| retime::set_ornament(h, env, takes, kind.map(str::as_bytes), nb.as_ref().map(|(u, d)| (u, d))))
            }).map(|_| ())
        })
    }
    /// a trill with its dotted line over the selected notes, in the first one's key
    fn trill_line(&mut self) -> Result<bool, String> {
        self.on_notes(|d, takes, notes| {
            let key = d.keys(takes, &notes[..1]).into_values().next().flatten().unwrap_or(0.0) as i64;
            let (up, down) = neighbours(notes[0].pitch as i64, key);
            d.undo("trill line", |d| d.edit(takes, &[], |h, env, _| retime::set_trill_line(h, env, takes, Num::I(up), Num::I(down), Some(key)))).map(|_| ())
        })
    }
    /// a grace note before each selected chord, a step of its key above it (a drum's: the same drum, a flam)
    fn grace(&mut self) -> Result<bool, String> {
        self.on_notes(|d, takes, notes| {
            let (keys, same) = (d.keys(takes, notes), d.drum_steps(takes, notes, 0));
            d.undo("grace note", |d| d.edit(takes, &[], |h, env, _| edits::add_grace(h, env, takes, &keys, &same, b"a"))).map(|_| ())
        })
    }

    /// an act of this file's by its name (None: not one of them): whether the score is to be read
    /// again
    pub(crate) fn mark_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        let on = |k: &str| op.get(k).and_then(Value::as_bool) == Some(true);
        let word = |k: &str| text(op, k).ok_or_else(|| format!("act: no {k}"));
        Some((|| match act {
            "artic" => { let (name, l) = (word("name")?, states(op)?);
                if let [(cc, v)] = l[..] { if cc as i64 == codes::CC_TREMOLO { return self.tremolo(name, v).map(Some) } }
                self.on_notes(|d, takes, _| d.articulate(name, takes, &l)).map(Some) }
            "state" => {
                let (name, cc, v) = (word("name")?, need(op, "cc")?, need(op, "value")?);
                self.on_notes(|d, takes, notes| d.state(name, takes, notes, cc as i32, v as i32)).map(Some)
            }
            "custom" => self.custom(word("text")?, word("effect")?).map(Some),
            "text_mark" if text(op, "class") == Some("tempo") => self.tempo_text(word("text")?).map(Some),
            "text_mark" => { let (t, class) = (word("text")?, text(op, "class")); self.on_notes(|d, takes, _| d.text_mark(takes, t, None, class)).map(Some) }
            "dynamic" => self.dynamic(word("name")?).map(Some),
            "hairpin" => self.hairpin(need(op, "dir")? as i32, on("text")).map(Some),
            "hairpin_text" => self.hairpin_text(int(op, "i").and_then(|i| usize::try_from(i).ok()).ok_or("act: no i")?, on("on")).map(Some),
            "slur" => self.slur().map(Some),
            "pedal" => self.pedal().map(Some),
            "ornament" => self.ornament(text(op, "kind")).map(Some),
            "trill_line" => self.trill_line().map(Some),
            "grace" => self.grace().map(Some),
            _ => Ok(None),
        })().transpose()?)
    }
}

/// a dynamic's level (an fp's: f's, held a moment), and whether it's an fp
fn level(name: &str) -> Result<(i32, bool), String> {
    let fp = name == "fp";
    let v = codes::dynamic_value(if fp { "f" } else { name }).ok_or_else(|| format!("act: no dynamic {name:?}"))?;
    Ok((v as i32, fp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ornaments_neighbours_in_the_key() {
        // C in C major: D (2), B (1); E: F (1), D (2); in A flat, G: A flat (1), F (2); D sharp's place
        // in E major: E (1), C sharp (2)
        assert_eq!([(60, 0), (64, 0), (67, -4), (63, 4)].map(|(p, k)| neighbours(p, k)), [(2, 1), (1, 2), (1, 2), (1, 2)]);
        // a note outside the key: its step's neighbours there, 1 to 3 semitones
        for p in 21..=108 { for k in -7..=7 { let (u, d) = neighbours(p, k); assert!((1..=3).contains(&u) && (1..=3).contains(&d), "{p} in {k}: {u} {d}") } }
    }

    #[test]
    fn the_staff_a_takes_dynamic_is_on() {
        assert_eq!(one_part([None, None]), None);
        assert_eq!((one_part([Some(1), Some(1)]), one_part([Some(2), None])), (Some(1), Some(2)));
        assert_eq!(one_part([Some(1), Some(2)]), None, "on both: as the track has it");
    }

    #[test]
    fn a_dynamics_level() {
        assert_eq!((level("mf").unwrap(), level("fp").unwrap()), ((80, false), (level("f").unwrap().0, true)));
        assert!(level("loud").is_err());
    }
}
