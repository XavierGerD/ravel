//! Score and MIDI apart (MIDI_PROFILES.md, phase 2, step 3): the project's Link mode, the
//! instrument's profile, and the notation lanes rendered through it into what the MIDI gets.
//!
//! The notation lanes keep the lanes' own encoding (CC15 = 3 a staccato, CC11 the dynamics...).
//! What reaches the MIDI, in the modes that send score changes to it (Push, Bidirectional), is the
//! instrument's profile's:
//! - before profiles, or the lanes off: the lanes as they are;
//! - None, or a profile not found: nothing;
//! - a profile of the user's: each event read as its marking through the lanes' own codes (profiles/codes.json)
//!   (CC15 = 3: staccato), written as the profile's rule for it (a CC rule: its controller and
//!   value; the other kinds, keyswitches and the rest, come with phase 3). Dynamics go to the
//!   profile's *Dynamics from* controller, each value mapped between the levels (ppp to fff) the
//!   two profiles give, so a hairpin's ramp stays a ramp.
//!
//! A controller can be more than one marking's (a library's articulation controller: legato 1,
//! staccato 2...), so it isn't a lane's own: wherever a marking begins or ends, each controller it
//! moves gets what the markings in force there give it, the first of them in the profile's order
//! (MARKINGS', as keyswitches go; a lane's own rest, arco or open, only where no other is), else
//! ord.'s value on it, else 0. A staccato under a slur sharing its controller: legato, staccato,
//! legato again, then 0 where the slur ends. In force are the clip's markings and those that carry
//! on (techniques, mutes, vibrato, a slur...) the track's clips before it leave on. A note's own
//! markings (staccato, tenuto, accents, tremolos) end where the clip's notes do: the score starts
//! each clip with them at rest, and a staccato left on would otherwise reach the next clip, the
//! host carrying a controller's last value on.

use std::collections::HashMap;
use std::path::Path;

use crate::lanes::{Event, Store};
use crate::profile_files::Listed;
use crate::profiles::{Profile, Value};

/// the Link mode: a setting of the user's (REAPER's ExtState ScoreEditor/link, kept across
/// sessions; decided 2026-11-08: project data had to be saved with the project, and was lost)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Off, Push, Pull, Bi }

/// the Link mode as the user set it
pub fn mode_of(h: &dyn score_host::Host) -> Mode { Mode::of(h.setting_get("ScoreEditor", "link").as_deref()) }
impl Mode {
    pub fn of(text: Option<&str>) -> Mode {
        match text { Some("off") => Mode::Off, Some("push") => Mode::Push, Some("pull") => Mode::Pull, _ => Mode::Bi }
    }
    /// ...as the setting has it ("bi": none saved)
    pub fn name(self) -> &'static str { match self { Mode::Off => "off", Mode::Push => "push", Mode::Pull => "pull", Mode::Bi => "bi" } }
    /// a score change is written to the MIDI
    pub fn pushes(self) -> bool { matches!(self, Mode::Push | Mode::Bi) }
    /// a MIDI change is taken into the score
    pub fn pulls(self) -> bool { matches!(self, Mode::Pull | Mode::Bi) }
}

/// the CC lanes the lanes' own encoding uses for markings (N.READ_CCS): the dynamics lane is the
/// store's other one
pub const READ_CCS: [i64; 11] = [15, 16, 18, 19, 20, 24, 25, 64, 102, 103, 111];
/// the lanes of a note's own markings (staccato, tenuto, accents, tremolos: source.rs's ARTIC_LANES): each clip
/// starts them at rest; the others carry on from clip to clip
pub const NOTE_LANES: [i64; 4] = [15, 24, 25, 102];
/// a lane of markings that carry on from clip to clip (techniques, mutes, vibrato, a slur, the pedal...)
pub fn carries_on(lane: i64) -> bool { READ_CCS.contains(&lane) && !NOTE_LANES.contains(&lane) }

/// the lanes' levels, ppp to fff (N.DYNAMICS), and their ids
const LEVELS: [&str; 8] = ["ppp", "pp", "p", "mp", "mf", "f", "ff", "fff"];

/// how an instrument's lanes reach its MIDI
#[derive(Clone, Debug, PartialEq)]
pub enum Rendering {
    /// as they are (no profiles given)
    Identity,
    /// not at all (None, or a profile not found)
    Nothing,
    /// through a profile's rules
    Rules(Rules),
}

/// a user profile's rules, as rendering needs them
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    /// a lane's (cc, value) as its marking, by the lanes' codes
    inverse: HashMap<(i64, i64), &'static str>,
    /// a lane with one marking (a slur's CC19, tenuto's CC24...): on at any value but its rest
    /// (the pedal's: down from 64), whatever the codes' file says it writes
    single: HashMap<i64, &'static str>,
    /// a marking's CC rule in the profile: (cc, value)
    cc: HashMap<&'static str, (i64, i64)>,
    /// the way back: a profile rule's (cc, value) as the lanes' own (lane, value)
    back: HashMap<(i64, i64), (i64, i64)>,
    /// a controller the markings of one lane go to, and that lane (its 0: the lane at rest; a controller of more
    /// than one lane's says nothing of which)
    rest: HashMap<i64, i64>,
    /// what's in force where a clip starts matters to its rendering: a controller a carrying-on marking and another
    /// lane's (or ord.) go to, or a carrying-on marking with a keyswitch
    entering_matters: bool,
    /// where the dynamics go (None: not to a controller: velocity, or nothing)
    dyn_cc: Option<i64>,
    /// the dynamics written as the notes' velocities too (Dynamics from: velocity, CC and velocity)
    pub dyn_velocity: bool,
    /// the levels: (the lanes' value, the profile's), those the profile gives a value
    levels: Vec<(i64, i64)>,
    /// a marking's keyswitch rule (phase 3): its note, velocity and channel (0-15); "ord" the one
    /// written when a marking with a keyswitch ends
    pub ks: HashMap<&'static str, Keyswitch>,
    /// the markings with a keyswitch, in the profile's order (a pitch read back as the first's)
    ks_order: Vec<(&'static str, Keyswitch)>,
    /// slurs and let ring are written in the notes' lengths too (the profile's `note_timing`)
    pub note_timing: bool,
    /// a lane's values no marking has are written as they are, and read back (the profile's `other_values`)
    other_values: bool,
    /// the tremolos' lane written as it is and read back, for a plugin that plays the editor's switch (the
    /// profile's `tremolo_switch`); its tremolo rules not used
    pub tremolo_switch: bool,
    /// a marking as the lanes' own encoding writes it: (lane, value)
    codes_of: HashMap<&'static str, (i64, i64)>,
    /// the profile's fp CC rule: (controller, value, then): the editor's fp in the dynamics lane
    /// (127, held at 127, then the next value) written as it says (phase 3, step 5)
    fp: Option<(i64, i64, i64)>,
    /// where the clip's sfz markings are (their notes' ppq; set per clip, `with_sfz`): an accent's
    /// value (the lanes have sfz as an accent) there is the profile's sfz rule, when it has one
    pub sfz_at: Vec<i64>,
    /// where the clip is (set per clip, `placed`)
    pub place: Place,
}

/// where a clip is, as its rendering needs it
#[derive(Clone, Debug, Default)]
pub struct Place {
    /// where its notes end: a note's markings still on there end then
    pub tail: Option<Tail>,
    /// the markings that carry on (not a note's own) the track's clips before it leave on: each lane's last event,
    /// each channel's, in the lanes' encoding
    pub entering: Vec<Event>,
}
/// (a clip's place doesn't make two renderings of a profile differ: a clip's view is made again when its own MIDI or
/// store changes, and its MIDI written again when what the clips before it leave on does)
impl PartialEq for Place { fn eq(&self, _: &Place) -> bool { true } }

/// where a clip's notes end, in its ticks: its last note's end, and its own
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tail { pub notes: i64, pub end: i64 }

/// a keyswitch rule: the note it plays, its velocity, its channel (0-15)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Keyswitch { pub pitch: i64, pub vel: i64, pub chan: i64 }

/// A program change rule is a keyswitch too (phase 3, step 4: a latching articulation select, the
/// same rendering, ord., reading back): its place in the keyswitches' "pitch" is PROGRAM + its
/// program (0-127, the file's 1-128 less one), above the notes'.
pub const PROGRAM: i64 = 128;
impl Keyswitch {
    /// a program change's, not a note's
    pub fn is_program(&self) -> bool { self.pitch >= PROGRAM }
}

/// a keyswitch rule's note, or a program change rule's (else None): velocity 100 and channel 1
/// when the file says none
fn ks_rule(rule: &Value) -> Option<Keyswitch> {
    if rule.get("type").is_some_and(|t| t.str_is("program")) {
        let program = rule.get("program")?.int()?.clamp(1, 128) - 1;
        let chan = rule.get("channel").and_then(Value::int).unwrap_or(1).clamp(1, 16) - 1;
        return Some(Keyswitch { pitch: PROGRAM + program, vel: 0, chan });
    }
    if !rule.get("type").is_some_and(|t| t.str_is("keyswitch")) { return None; }
    let pitch = rule.get("note")?.int()?.clamp(0, 127);
    let vel = rule.get("velocity").and_then(Value::int).unwrap_or(100).clamp(1, 127);
    let chan = rule.get("channel").and_then(Value::int).unwrap_or(1).clamp(1, 16) - 1;
    Some(Keyswitch { pitch, vel, chan })
}

/// a keyswitch note to write: where (the marking's event, a tick before its note), and which
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KsNote { pub ppq: i64, pub ks: Keyswitch }

/// a CC rule's (cc, value): its value, else `dflt`
fn cc_rule(rule: &Value, dflt: Option<i64>) -> Option<(i64, i64)> {
    if !rule.get("type").is_some_and(|t| t.str_is("cc")) { return None; }
    let cc = rule.get("cc")?.int()?;
    let v = rule.get("value").and_then(Value::int).or(dflt)?;
    Some((cc, v))
}
/// a rule of the codes' file as the notation lanes hold its marking: (lane, value). A CC
/// rule's; a Shorten rule's too, which keeps the lane it's written on (staccato: shortened, and
/// CC15 = 3)
fn code_of(rule: &Value) -> Option<(i64, i64)> {
    if rule.get("type").is_some_and(|t| t.str_is("shorten")) {
        return Some((rule.get("cc")?.int()?, rule.get("value")?.int()?));
    }
    cc_rule(rule, None)
}

/// How much shorter a profile plays its staccato notes (MIDI_PROFILES.md, phase 3: the Shorten
/// rule): for each value of the staccato lane (CC15: 3 staccato, 4 staccatissimo, as
/// the codes' file has them), the played length's share of the written one, from the
/// marking's Shorten rule (its `length`, a percent). A marking with another rule: none (played as
/// written; a library's staccato plays short itself).
pub fn shorten_factors(profile: &Profile, own: &Profile) -> Vec<(i64, f64)> {
    let mut out = Vec::new();
    for id in ["staccato", "staccatissimo"] {
        let Some(r) = rule(profile, id).filter(|r| r.get("type").is_some_and(|t| t.str_is("shorten"))) else { continue };
        let Some(len) = r.get("length").and_then(Value::int) else { continue };
        let Some((_, v)) = rule(own, id).and_then(code_of) else { continue };
        out.push((v, len.clamp(1, 100) as f64 / 100.0));
    }
    out
}

/// The tremolos a profile plays as repeated notes: the editor's stroke count (CC102: 1, 2, 3) and how far apart
/// they are (quarter notes; 0: 32nds, twice as fast until there are 13 a second). Three strokes without a rule
/// of their own go by the unmeasured one's.
pub fn repeat_rates(profile: &Profile) -> Vec<(i64, f64)> {
    // (a plugin plays them, told by the editor's switch)
    if profile.tremolo_switch() { return Vec::new() }
    let rate = |id: &str| {
        let r = rule(profile, id).filter(|r| r.get("type").is_some_and(|t| t.str_is("repeat")))?.get("rate")?;
        [("8ths", 0.5), ("16ths", 0.25), ("32nds", 0.125), ("unmeasured", 0.0)].iter().find(|x| r.str_is(x.0)).map(|x| x.1)
    };
    let third = if ruled(profile, "tremolo_3") { "tremolo_3" } else { "tremolo_unmeasured" };
    [(1, "tremolo_1"), (2, "tremolo_2"), (3, third)].into_iter().filter_map(|(v, id)| Some((v, rate(id)?))).collect()
}
/// whether a profile plays a marking at all
fn ruled(p: &Profile, id: &str) -> bool { rule(p, id).and_then(|r| r.get("type")).is_some_and(|t| !t.str_is("none")) }

/// the notation lanes' codes, written as a profile (profiles/codes.json): the marking each value of a lane is
fn own_codes<T>(f: impl FnOnce(&Profile) -> T) -> T {
    thread_local!(static OWN: Profile = crate::profiles::from_json(include_bytes!("../profiles/codes.json")).expect("the lanes' codes"));
    OWN.with(f)
}
fn rule<'a>(p: &'a Profile, id: &str) -> Option<&'a Value> { p.rules.iter().find(|(k, _)| *k == id).map(|(_, v)| v) }

impl Rules {
    /// a user profile's rules, read through the lanes' own codes
    pub fn of(profile: &Profile, own: &Profile) -> Rules {
        let mut inverse = HashMap::new();
        let mut cc = HashMap::new();
        // (three strokes: the unmeasured tremolo's rule where they have none)
        let third = if ruled(profile, "tremolo_3") { "tremolo_3" } else { "tremolo_unmeasured" };
        for &(id, ref r) in &own.rules {
            // (sfz is written as an accent, CC25 = 8: the lane's value is the accent; an sfz is
            // told by its marking, sfz_at)
            if id == "sfz" { continue; }
            if let Some(k) = code_of(r) {
                inverse.entry(k).or_insert(id);
            }
            // (the editor's tremolo lane: 1, 2, 3 strokes as its values, unmeasured 3 as well:
            // the codes' file has their rate, not their lane)
            match id {
                "tremolo_1" => { inverse.entry((crate::codes::CC_TREMOLO, 1)).or_insert(id); }
                "tremolo_2" => { inverse.entry((crate::codes::CC_TREMOLO, 2)).or_insert(id); }
                "tremolo_3" => { inverse.entry((crate::codes::CC_TREMOLO, 3)).or_insert(third); }
                _ => {}
            }
        }
        // (the tremolos' rules, when the editor's switch goes to the MIDI as it is: not used)
        let used = |id: &str| !(profile.tremolo_switch() && id.starts_with("tremolo_"));
        for &(id, ref r) in profile.rules.iter().filter(|r| used(r.0)) {
            // (a Shorten rule with a controller: with other_values, sent beside the shorter note)
            let short = profile.other_values() && r.get("type").is_some_and(|t| t.str_is("shorten"));
            if let Some(k) = cc_rule(r, Some(127)).or_else(|| if short { code_of(r) } else { None }) { cc.insert(id, k); }
        }
        let mut by_lane: HashMap<i64, Vec<&'static str>> = HashMap::new();
        for (&(lane, _), &id) in &inverse { by_lane.entry(lane).or_default().push(id); }
        let single = by_lane.into_iter().filter(|(lane, ids)| ids.len() == 1 && *lane != crate::codes::CC_DYNAMICS)
            .map(|(lane, ids)| (lane, ids[0])).collect();
        let dyn_cc = rule(profile, "dyn_source").and_then(|r| {
            let t = r.get("type")?;
            if t.str_is("cc") || t.str_is("cc_velocity") { r.get("cc")?.int() } else { None }
        });
        let dyn_velocity = rule(profile, "dyn_source").and_then(|r| r.get("type")).is_some_and(|t| t.str_is("velocity") || t.str_is("cc_velocity"));
        let levels = LEVELS.iter().filter_map(|&id| {
            let from = rule(own, id).and_then(|r| cc_rule(r, None))?.1;
            let to = rule(profile, id).and_then(|r| cc_rule(r, None))?.1;
            Some((from, to))
        }).collect();
        // (the way back: each marking's rule as the lanes have it; the editor's tremolo values)
        let mut back = HashMap::new();
        let mut lanes_on: HashMap<i64, Vec<i64>> = HashMap::new();     // (each controller's lanes)
        for (&id, &(pcc, pv)) in &cc {
            let own_rule = rule(own, id).and_then(code_of);
            let own_val = own_rule.or(match id {
                "tremolo_1" => Some((crate::codes::CC_TREMOLO, 1)),
                "tremolo_2" => Some((crate::codes::CC_TREMOLO, 2)),
                "tremolo_3" | "tremolo_unmeasured" => Some((crate::codes::CC_TREMOLO, 3)),
                _ => None,
            });
            let Some((lane, v)) = own_val else { continue };
            if LEVELS.contains(&id) || id == "dyn_source" || id == "hairpin" || id == "fp" { continue; }
            back.entry((pcc, pv)).or_insert((lane, v));
            let on = lanes_on.entry(pcc).or_default();
            if !on.contains(&lane) { on.push(lane) }
        }
        let rest: HashMap<i64, i64> = lanes_on.iter().filter(|(_, l)| l.len() == 1).map(|(&c, l)| (c, l[0])).collect();
        let ks_order: Vec<(&'static str, Keyswitch)> = profile.rules.iter().filter(|r| used(r.0)).filter_map(|&(id, ref r)| ks_rule(r).map(|k| (id, k))).collect();
        let ks = ks_order.iter().copied().collect();
        // (each marking as the lanes hold it: the lanes' code; a one-marking lane's on as 1,
        // as the editor writes it; the editor's tremolo values)
        let mut codes_of: HashMap<&'static str, (i64, i64)> = HashMap::new();
        for (&(lane, v), &id) in &inverse { codes_of.entry(id).or_insert((lane, v)); }
        for (&lane, &id) in &single { codes_of.insert(id, (lane, 1)); }
        // (sfz: an accent, its marking told by sfz_drawn)
        codes_of.insert("sfz", (crate::codes::CC_ACCENT, 8));
        let fp = rule(profile, "fp").filter(|r| r.get("type").is_some_and(|t| t.str_is("cc"))).and_then(|r| {
            Some((r.get("cc")?.int()?, r.get("value").and_then(Value::int).unwrap_or(127), r.get("after").and_then(Value::int).unwrap_or(49)))
        });
        let ord_cc = cc.get("ord").map(|o| o.0);
        let entering_matters = lanes_on.iter().any(|(&c, l)| l.iter().any(|&x| carries_on(x)) && (l.len() > 1 || Some(c) == ord_cc))
            || ks_order.iter().any(|(id, _)| codes_of.get(id).is_some_and(|c| carries_on(c.0)));
        Rules { inverse, single, cc, back, rest, entering_matters, dyn_cc, dyn_velocity, levels, ks, ks_order, codes_of, fp, note_timing: profile.note_timing(),
                other_values: profile.other_values(), tremolo_switch: profile.tremolo_switch(), sfz_at: Vec::new(), place: Place::default() }
    }

    /// a dynamics value of the lanes' as the profile's: between the levels both give, in
    /// proportion; below the softest, scaled down to 0; above the loudest, that level's
    fn level(&self, v: i64) -> i64 {
        let l = &self.levels;
        let Some(&(f0, t0)) = l.first() else { return v };
        if v <= f0 { return if f0 > 0 { (v * t0 + f0 / 2) / f0 } else { t0 } }
        for w in l.windows(2) {
            let ((fa, ta), (fb, tb)) = (w[0], w[1]);
            if v <= fb {
                if fb == fa { return tb; }
                let x = ta as f64 + (tb - ta) as f64 * (v - fa) as f64 / (fb - fa) as f64;
                return x.round() as i64;
            }
        }
        l.last().map_or(v, |&(_, t)| t)
    }

    /// the profile's dynamics value as the lanes' (level's inverse)
    fn unlevel(&self, v: i64) -> i64 {
        let mut l: Vec<(i64, i64)> = self.levels.iter().map(|&(f, t)| (t, f)).collect();
        l.sort_unstable();
        Rules { levels: l, ..self.clone() }.level(v)
    }
}

impl Rendering {
    /// the rendering for one clip: a profile's rules told where the clip's sfz markings are
    /// (their notes' ppq), else as it is
    pub fn with_sfz(&self, at: Vec<i64>) -> Rendering {
        match self {
            Rendering::Rules(r) if !at.is_empty() || !r.sfz_at.is_empty() => Rendering::Rules(Rules { sfz_at: at, ..r.clone() }),
            other => other.clone(),
        }
    }
    /// ...told where the clip is
    pub fn placed(&self, place: Place) -> Rendering {
        match self {
            Rendering::Rules(r) => Rendering::Rules(Rules { place, ..r.clone() }),
            other => other.clone(),
        }
    }
    /// whether what the clips before a clip leave on changes how it renders (Place's `entering`)
    pub fn needs_entering(&self) -> bool { matches!(self, Rendering::Rules(r) if r.entering_matters) }
}

/// the controller the dynamics go to in the MIDI (adjusted ones there are scaled, not replaced)
pub fn dyn_out(r: &Rendering, lanes: &[i64]) -> Option<i64> {
    match r {
        Rendering::Identity => lanes.iter().copied().find(|c| !READ_CCS.contains(c)),
        Rendering::Nothing => None,
        Rendering::Rules(rules) => rules.dyn_cc,
    }
}

/// a value adjusted by hand (played, where `old` was written) moved by the marking's change to
/// `new`: played x new / old (as velocity from dynamics does), 0 to 127
pub fn scale(played: i64, new: i64, old: i64) -> i64 {
    if old <= 0 { return new; }
    ((played as f64 * new as f64 / old as f64).round() as i64).clamp(0, 127)
}

/// a rendered event and the store event it came from (its index in the store's events): `reset`
/// when it is the controller of the marking before going back to 0
#[derive(Clone, Debug, PartialEq)]
pub struct Rendered { pub e: Event, pub origin: usize, pub reset: bool }

/// the store's events as the MIDI is to get them
pub fn render(r: &Rendering, store: &Store) -> Vec<Event> { render_tagged(r, store).into_iter().map(|t| t.e).collect() }

/// render, each event with where it came from
pub fn render_tagged(r: &Rendering, store: &Store) -> Vec<Rendered> {
    match r {
        Rendering::Identity => store.events.iter().enumerate().map(|(i, e)| Rendered { e: e.clone(), origin: i, reset: false }).collect(),
        Rendering::Nothing => Vec::new(),
        Rendering::Rules(rules) => {
            let dyn_lane = store.lanes.iter().copied().find(|c| !READ_CCS.contains(c));
            let mut out = Vec::new();
            // (the store's events, then the note markings' ends where the clip's notes end, by place)
            let n = store.events.len();
            let closes = rules.closes(store);
            let at = |k: usize| if k < n { &store.events[k] } else { &closes[k - n].0 };
            let mut order: Vec<usize> = (0..n + closes.len()).collect();
            order.sort_by_key(|&k| { let e = at(k); (e.ppq, e.cc, e.chan, k) });
            // (the editor's fp in the dynamics lane, per channel: 127, held at 127 (a ramp), then
            // the next value; by their events: 0 its start, 1 its hold, 2 after)
            let mut fp_role: HashMap<usize, u8> = HashMap::new();
            if rules.fp.is_some() {
                let mut by_chan: HashMap<i64, Vec<usize>> = HashMap::new();
                for &i in order.iter().filter(|&&k| k < n) { if Some(store.events[i].cc) == dyn_lane { by_chan.entry(store.events[i].chan).or_default().push(i); } }
                for list in by_chan.values() {
                    for w in list.windows(3) {
                        let (a, b) = (&store.events[w[0]], &store.events[w[1]]);
                        // (not fff held, then a diminuendo: down to p, within a quarter)
                        let end = &store.events[w[2]];
                        let down = crate::codes::nearest_dynamic(end.v) == "p" && end.ppq - a.ppq <= 960;
                        if a.v == 127 && a.shape == 0 && b.v == 127 && b.shape != 0 && down { fp_role.insert(w[0], 0); fp_role.insert(w[1], 1); fp_role.insert(w[2], 2); }
                    }
                }
            }
            let mut held = Held::new(rules);
            for e in &rules.place.entering { held.enter(e) }
            held.entered();
            for k in order {
                // (a note marking's end: from the event that left it on, the controller going back)
                let (e, i, closing) = if k < n { (&store.events[k], k, false) } else { (&closes[k - n].0, closes[k - n].1, true) };
                if Some(e.cc) == dyn_lane {
                    if let (Some(&role), Some((cc, v, after))) = (fp_role.get(&i), rules.fp) {
                        out.push(Rendered { e: Event { cc, chan: e.chan, ppq: e.ppq, v: if role == 2 { after } else { v }, shape: e.shape }, origin: i, reset: false });
                    } else if let Some(cc) = rules.dyn_cc {
                        out.push(Rendered { e: Event { cc, chan: e.chan, ppq: e.ppq, v: rules.level(e.v).clamp(0, 127), shape: e.shape }, origin: i, reset: false });
                    }
                    continue;
                }
                // (the editor's tremolo switch, for a plugin that plays it: as it is)
                if rules.tremolo_switch && e.cc == crate::codes::CC_TREMOLO {
                    out.push(Rendered { e: e.clone(), origin: i, reset: closing });
                    continue;
                }
                held.event(e, i, closing, &mut out);
            }
            out
        }
    }
}

/// what a lane's marking in force gives a controller: its value there, and its rank among the markings in force on it
#[derive(Clone, Copy, Debug)]
struct Part { cc: i64, v: i64, rank: usize }
/// the rank of a value no marking has, written as it is (other_values): under every marking on its controller
const RAW: usize = usize::MAX;

/// the markings in force as a clip renders (each lane's, by lane and channel), and what each controller (by
/// controller and channel) was last given
struct Held<'a> {
    rules: &'a Rules,
    parts: HashMap<(i64, i64), Part>,
    sent: HashMap<(i64, i64), i64>,
}

impl<'a> Held<'a> {
    fn new(rules: &'a Rules) -> Held<'a> { Held { rules, parts: HashMap::new(), sent: HashMap::new() } }

    /// a lane's event as the part it puts in force (None: its lane at rest, or a marking the profile doesn't write
    /// to a controller), and whether it is written as it is (a value no marking has, with other_values)
    fn part(&self, e: &Event) -> (Option<Part>, bool) {
        let id = self.rules.marking_of(e);
        if self.rules.passes(e, id) { return ((e.v != 0).then_some(Part { cc: e.cc, v: e.v, rank: RAW }), true) }
        (id.and_then(|id| self.rules.cc.get(id).map(|&(cc, v)| Part { cc, v, rank: self.rules.rank(id) })), false)
    }
    /// a controller's value with nothing in force on it: ord.'s where ord. goes to it, else 0
    fn rest(&self, cc: i64) -> i64 { self.rules.cc.get("ord").filter(|o| o.0 == cc).map_or(0, |o| o.1) }
    /// the marking in force that a controller has (the first by rank), with its lane
    fn best(&self, cc: i64, chan: i64) -> Option<(i64, Part)> {
        self.parts.iter().filter(|(k, p)| k.1 == chan && p.cc == cc).map(|(k, p)| (k.0, *p)).min_by_key(|(lane, p)| (p.rank, *lane))
    }

    /// a marking the clips before leave on, in force from the clip's start
    fn enter(&mut self, e: &Event) {
        if let (Some(p), _) = self.part(e) { self.parts.insert((e.cc, e.chan), p); }
    }
    /// ...and the controllers as those markings left them
    fn entered(&mut self) {
        let on: Vec<(i64, i64)> = self.parts.iter().map(|(k, p)| (p.cc, k.1)).collect();
        for (cc, chan) in on {
            let v = self.best(cc, chan).map_or_else(|| self.rest(cc), |b| b.1.v);
            self.sent.insert((cc, chan), v);
        }
    }

    /// A lane's event (`origin`: the store's event it comes from; `closing`: a note marking's end, where the
    /// clip's notes end), each controller it moves written as the markings in force then give it: the one the
    /// marking before had, ord.'s where a marking ends with its lane at rest (ord. said), its own (said again: a
    /// staccato after a staccato). One that doesn't change (another marking in force over it) isn't written.
    fn event(&mut self, e: &Event, origin: usize, closing: bool, out: &mut Vec<Rendered>) {
        let key = (e.cc, e.chan);
        let (new, pass) = self.part(e);
        let old = match new { Some(p) => self.parts.insert(key, p), None => self.parts.remove(&key) };
        let ord = self.rules.cc.get("ord").map(|o| o.0).filter(|_| !pass && new.is_none() && old.is_some());
        let own = if pass { Some(e.cc) } else { new.map(|p| p.cc) };
        let mut moved: Vec<i64> = Vec::new();
        for cc in [old.map(|p| p.cc), ord, own].into_iter().flatten() { if !moved.contains(&cc) { moved.push(cc) } }
        for cc in moved {
            let best = self.best(cc, e.chan);
            let v = best.map_or_else(|| self.rest(cc), |b| b.1.v);
            // (its own marking's value, or its own value as it is; else the controller back to what else is in
            // force, or to its rest)
            let mine = (pass && cc == e.cc) || (Some(cc) == own && best.is_some_and(|(lane, _)| lane == e.cc));
            let was = self.sent.get(&(cc, e.chan)).copied().unwrap_or_else(|| self.rest(cc));
            if v == was && !mine && Some(cc) != ord { continue }
            let shape = if pass && cc == e.cc && v == e.v { e.shape } else { 0 };
            out.push(Rendered { e: Event { cc, chan: e.chan, ppq: e.ppq, v, shape }, origin, reset: closing || !mine });
            self.sent.insert((cc, e.chan), v);
        }
    }
}

/// The keyswitch notes a store's markings make through a profile (MIDI_PROFILES.md, phase 3), for
/// the clip's notes (`notes`: each one the score plays, (ppq, channel)). Each note, in time order,
/// needs the keyswitch of its articulation: the first of the profile's markings with a keyswitch
/// in force there (the lanes' values at the note, voice 2's own on its channel; before a lane's
/// first event, what the clips before leave on; arco and open last: Rules::rank), else ord.'s. A
/// keyswitch is written before a note only when it isn't the one in force already (a staccato
/// after a staccato: none; an ordinary note after one: ord.), and before the first note always, so
/// the library starts where the score does. A chord (notes at one place) needs one. Written a tick
/// before its note (at it, for a note at the clip's start). The lanes as they are, and None: none.
pub fn keyswitches(r: &Rendering, store: &Store, notes: &[(i64, i64)]) -> Vec<KsNote> {
    keyswitches_tagged(r, store, notes).into_iter().map(|(n, _, _)| n).collect()
}

/// keyswitches, each with the store event its marking is in force from (its index in the store's
/// events; ord.'s: the note's place has none, usize::MAX) and whether it is ord.'s
pub fn keyswitches_tagged(r: &Rendering, store: &Store, notes: &[(i64, i64)]) -> Vec<(KsNote, usize, bool)> {
    let Rendering::Rules(rules) = r else { return Vec::new() };
    if rules.ks.is_empty() { return Vec::new(); }
    let dyn_lane = store.lanes.iter().copied().find(|c| !READ_CCS.contains(c));
    // (each lane's events by side, in time order: voice 2's on channel 2 (1), the others'; a
    // slur's lane is the staff's, both voices')
    let side = |cc: i64, chan: i64| cc != crate::codes::CC_LEGATO && chan == 1;
    let mut lanes: HashMap<(i64, bool), Vec<usize>> = HashMap::new();
    for (i, e) in store.events.iter().enumerate() {
        if Some(e.cc) == dyn_lane { continue; }
        lanes.entry((e.cc, side(e.cc, e.chan))).or_default().push(i);
    }
    for v in lanes.values_mut() { v.sort_by_key(|&i| (store.events[i].ppq, i)); }
    // (what the clips before leave on: a lane's marking before its first event in the clip)
    let entering: HashMap<(i64, bool), &Event> = rules.place.entering.iter().filter(|e| Some(e.cc) != dyn_lane)
        .map(|e| ((e.cc, side(e.cc, e.chan)), e)).collect();
    let mut keys: Vec<(i64, bool)> = lanes.keys().chain(entering.keys()).copied().collect();
    keys.sort_unstable();
    keys.dedup();
    let mut order: Vec<(i64, i64)> = notes.to_vec();
    order.sort_by_key(|&(p, c)| (p, c == 1));                // (at one place, voice 1's first)
    let mut out: Vec<(KsNote, usize, bool)> = Vec::new();
    let mut cur: Option<Keyswitch> = None;
    let mut last_at: Option<i64> = None;
    for (ppq, chan) in order {
        if last_at == Some(ppq) { continue; }                // (a chord: its first note's)
        last_at = Some(ppq);
        // (the markings in force at the note: each lane's last value up to it)
        let mut best: Option<(usize, &'static str, usize)> = None;   // (rank, marking, its event)
        for &(cc, two) in &keys {
            let mine = if cc == crate::codes::CC_LEGATO { !two } else { two == (chan == 1) };
            if !mine { continue; }
            let list = lanes.get(&(cc, two)).map_or(&[][..], Vec::as_slice);
            let n = list.partition_point(|&i| store.events[i].ppq <= ppq);
            let (e, i) = match n.checked_sub(1).and_then(|k| list.get(k)) {
                Some(&i) => (&store.events[i], i),
                None => match entering.get(&(cc, two)) { Some(&e) => (e, usize::MAX), None => continue },
            };
            let Some(id) = rules.marking_of(e).filter(|id| rules.ks.contains_key(id)) else { continue };
            let k = rules.rank(id);
            if best.is_none_or(|b| k < b.0) { best = Some((k, id, i)); }
        }
        let need = match best {
            Some((_, id, i)) => Some((rules.ks[id], i, false)),
            None => rules.ks.get("ord").map(|&k| (k, usize::MAX, true)),
        };
        let Some((k, origin, ord)) = need else { continue };
        if cur == Some(k) { continue; }
        cur = Some(k);
        out.push((KsNote { ppq: if ppq > 0 { ppq - 1 } else { ppq }, ks: k }, origin, ord));
    }
    out
}

impl Rules {
    /// A marking's rank among those in force on one controller, or with a keyswitch: the first in the profile's
    /// order (MARKINGS': a note's own markings, then techniques, mutes, vibrato, a slur...), but a lane's own rest
    /// (arco, open: its lane's 0) only where no other is in force, as ord. is.
    fn rank(&self, id: &str) -> usize {
        let at = crate::profiles::MARKINGS.iter().position(|m| *m == id).unwrap_or(crate::profiles::MARKINGS.len());
        if self.codes_of.get(id).is_some_and(|c| c.1 == 0) { at + crate::profiles::MARKINGS.len() + 1 } else { at }
    }

    /// Where a note's markings end (the clip's place's tail), as lane events at rest, each with the store's event
    /// that left its lane on: each note lane's on each channel, still on after its last event in the clip, ends
    /// where the clip's last note does (after that event, when later), before the clip's end.
    fn closes(&self, store: &Store) -> Vec<(Event, usize)> {
        let Some(t) = self.place.tail.filter(|t| t.end > 0) else { return Vec::new() };
        let mut last: HashMap<(i64, i64), usize> = HashMap::new();
        for (i, e) in store.events.iter().enumerate() {
            if !NOTE_LANES.contains(&e.cc) || e.ppq >= t.end { continue }
            // (the store is in place order; a lane's later event at one place after)
            if last.get(&(e.cc, e.chan)).is_none_or(|&j| store.events[j].ppq <= e.ppq) { last.insert((e.cc, e.chan), i); }
        }
        let mut out: Vec<(Event, usize)> = last.into_iter().filter(|(_, i)| store.events[*i].v != 0).map(|((cc, chan), i)| {
            let at = t.notes.max(store.events[i].ppq + 1).min(t.end - 1).max(store.events[i].ppq);
            (Event { cc, chan, ppq: at, v: 0, shape: 0 }, i)
        }).collect();
        out.sort_by_key(|(e, _)| (e.ppq, e.cc, e.chan));
        out
    }

    /// whether a lane's event is written as it is: no marking's, or a one-marking lane's other value (a half pedal).
    /// Never the tremolos' lane: the editor's own
    fn passes(&self, e: &Event, id: Option<&'static str>) -> bool {
        self.other_values && e.cc != crate::codes::CC_TREMOLO
            && (id.is_none() || (id != Some("sfz") && e.v != 1 && !self.inverse.contains_key(&(e.cc, e.v))))
    }
    /// the marking a lane's event is, by the lanes' codes (a one-marking lane: on at any
    /// value but its rest)
    fn marking_of(&self, e: &Event) -> Option<&'static str> {
        // (an accent at one of the clip's sfz markings, the profile having a rule for sfz: the sfz)
        if e.cc == crate::codes::CC_ACCENT && e.v == 8 && (self.cc.contains_key("sfz") || self.ks.contains_key("sfz"))
            && self.sfz_at.iter().any(|&p| (p - e.ppq).abs() <= 2) {
            return Some("sfz");
        }
        let active = if e.cc == crate::codes::CC_PEDAL { e.v >= 64 } else { e.v != 0 };
        self.inverse.get(&(e.cc, e.v)).or_else(|| if active { self.single.get(&e.cc) } else { None }).copied()
    }
}

/// The store with the MIDI's keyswitch notes taken in (Pull, Bidirectional: phase 3, step 2), as
/// pull does for the CCs, the editor's list of its keyswitch notes (`written`, "ppq:pitch") being
/// the snapshot. Where `within` says (by ppq):
/// - a keyswitch the store makes, the editor wrote and the MIDI no longer has (deleted by hand):
///   its marking taken out, the whole run of it on its lane (latching: one keyswitch for it);
/// - a note on a keyswitch pitch the editor didn't write (drawn by hand): its marking put in
///   where it is (the first of the profile's markings with that keyswitch), on voice 1's channel;
///   ord.'s ends the markings with a keyswitch in force there (their lanes at rest);
/// - one the editor wrote that the store no longer makes (an edit made in Off): as it is.
/// The store, whether it changed, and the editor's keyswitch notes now: those it wrote still in
/// the MIDI, and those the store now makes that are there (drawn by hand, now the score's).
/// (`notes`: the MIDI's notes, (ppq, pitch); `played`: the score's, (ppq, channel), as keyswitches
/// takes them)
pub fn pull_keyswitches(r: &Rendering, store: &Store, written: &std::collections::HashSet<String>, notes: &[(i64, i64)],
                        played: &[(i64, i64)], within: &dyn Fn(i64) -> bool) -> (Store, bool, Vec<String>) {
    use std::collections::HashSet;
    let key = |ppq: i64, pitch: i64| format!("{ppq}:{pitch}");
    let in_midi: HashSet<String> = notes.iter().map(|&(p, n)| key(p, n)).collect();
    let Rendering::Rules(rules) = r else {
        return (store.clone(), false, written.iter().filter(|k| in_midi.contains(*k)).cloned().collect());
    };
    let tagged = keyswitches_tagged(r, store, played);
    let expected: HashSet<String> = tagged.iter().map(|(n, _, _)| key(n.ppq, n.ks.pitch)).collect();
    let mut drop: HashSet<usize> = HashSet::new();
    let mut changed = false;
    for (n, origin, ord) in &tagged {
        let k = key(n.ppq, n.ks.pitch);
        if *ord || *origin == usize::MAX || !within(n.ppq) || in_midi.contains(&k) || !written.contains(&k) { continue; }
        // (deleted by hand: the run of its marking on its lane, from its event)
        let first = &store.events[*origin];
        let mut run: Vec<usize> = (0..store.events.len())
            .filter(|&i| { let e = &store.events[i]; e.cc == first.cc && e.chan == first.chan && e.ppq >= first.ppq }).collect();
        run.sort_by_key(|&i| store.events[i].ppq);
        for i in run {
            if store.events[i].v != first.v { break; }
            drop.insert(i);
        }
        changed = true;
    }
    let mut events: Vec<Event> = store.events.iter().enumerate().filter(|(i, _)| !drop.contains(i)).map(|(_, e)| e.clone()).collect();
    // (drawn by hand: on a keyswitch pitch, neither the editor's nor one the store makes there)
    let mut drawn: Vec<(i64, i64)> = notes.iter().copied()
        .filter(|&(p, n)| within(p) && !written.contains(&key(p, n)) && !expected.contains(&key(p, n))).collect();
    drawn.sort_unstable();
    for (ppq, pitch) in drawn {
        if let Some(&(id, _)) = rules.ks_order.iter().find(|(id, k)| k.pitch == pitch && *id != "ord") {
            let Some(&(lane, v)) = rules.codes_of.get(id) else { continue };
            events.retain(|e| !(e.ppq == ppq && e.cc == lane && e.chan == 0));
            events.push(Event { cc: lane, chan: 0, ppq, v, shape: 0 });
            changed = true;
        } else if rules.ks.get("ord").is_some_and(|k| k.pitch == pitch) {
            // (ord.: each lane whose marking in force has a keyswitch, at rest from here)
            let mut last: HashMap<(i64, i64), &Event> = HashMap::new();
            let mut sorted: Vec<&Event> = events.iter().filter(|e| e.ppq <= ppq).collect();
            sorted.sort_by_key(|e| e.ppq);
            for e in sorted { last.insert((e.cc, e.chan), e); }
            let rests: Vec<Event> = last.values().filter(|e| rules.marking_of(e).is_some_and(|id| rules.ks.contains_key(id)))
                .map(|e| Event { cc: e.cc, chan: e.chan, ppq, v: 0, shape: 0 }).collect();
            for x in rests {
                events.retain(|e| !(e.ppq == x.ppq && e.cc == x.cc && e.chan == x.chan));
                events.push(x);
                changed = true;
            }
        }
    }
    events.sort_by(|a, b| (a.ppq, a.cc, a.chan).cmp(&(b.ppq, b.cc, b.chan)));
    let out = Store { lanes: store.lanes.clone(), events };
    let mut now: Vec<String> = written.iter().filter(|k| in_midi.contains(*k)).cloned().collect();
    for n in keyswitches(r, &out, played) {
        let k = key(n.ppq, n.ks.pitch);
        if in_midi.contains(&k) && !now.contains(&k) { now.push(k); }
    }
    now.sort();
    (out, changed, now)
}

/// where the MIDI has a profile's sfz (its CC's value or its keyswitch, not its accent's too): what's read back
/// there is an accent with the marking (midi: its controller messages; notes: its notes, (ppq, pitch))
pub fn sfz_drawn(r: &Rendering, midi: &[Event], notes: &[(i64, i64)]) -> Vec<i64> {
    let Rendering::Rules(rules) = r else { return Vec::new() };
    let cc = rules.cc.get("sfz").filter(|s| rules.cc.get("accent") != Some(s));
    let ks = rules.ks.get("sfz").filter(|k| !rules.ks_order.iter().any(|(id, o)| *id != "sfz" && o.pitch == k.pitch));
    let mut out: Vec<i64> = midi.iter().filter(|e| cc == Some(&(e.cc, e.v))).map(|e| e.ppq)
        .chain(notes.iter().filter(|n| ks.is_some_and(|k| k.pitch == n.1)).map(|n| n.0)).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// the pitches a profile's keyswitches play (the score leaves notes on them out: one drawn by hand
/// in the piano roll is a keyswitch too)
pub fn keyswitch_pitches(r: &Rendering) -> Vec<i64> {
    let Rendering::Rules(rules) = r else { return Vec::new() };
    let mut v: Vec<i64> = rules.ks.values().filter(|k| !k.is_program()).map(|k| k.pitch).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// a MIDI event read as the notation lanes have it (the lanes' own encoding), through the
/// instrument's profile: None when no rule of it writes that (it stays the MIDI's own)
pub fn read_back(r: &Rendering, lanes: &[i64], e: &Event) -> Option<Event> {
    match r {
        Rendering::Identity => lanes.contains(&e.cc).then(|| e.clone()),
        Rendering::Nothing => None,
        Rendering::Rules(rules) => {
            let dyn_lane = lanes.iter().copied().find(|c| !READ_CCS.contains(c));
            if rules.tremolo_switch && e.cc == crate::codes::CC_TREMOLO { return lanes.contains(&e.cc).then(|| e.clone()); }
            if Some(e.cc) == rules.dyn_cc {
                return dyn_lane.map(|cc| Event { cc, v: rules.unlevel(e.v).clamp(0, 127), ..e.clone() });
            }
            if let Some(&(lane, v)) = rules.back.get(&(e.cc, e.v)) { return Some(Event { cc: lane, v, shape: 0, ..e.clone() }); }
            // (a controller a marking goes to, back to 0: its lane at rest)
            if e.v == 0 {
                if let Some(&lane) = rules.rest.get(&e.cc) { return Some(Event { cc: lane, v: 0, shape: 0, ..e.clone() }); }
            }
            (rules.other_values && e.cc != crate::codes::CC_TREMOLO && READ_CCS.contains(&e.cc) && lanes.contains(&e.cc)).then(|| e.clone())
        }
    }
}

/// The store with the MIDI's changes taken in (Pull, Bidirectional: step 4), the MIDI being its
/// unmuted controller messages now and `gen` what was last rendered there. Each event the store
/// renders to, against the MIDI:
/// - there as rendered: as it is;
/// - at its place with another value (changed by hand): its marking takes the value, read back
///   through the profile;
/// - gone, though it was written (in `gen`): its marking taken out;
/// - gone, never written (an edit made while the MIDI wasn't written): as it is.
/// A MIDI event neither rendered nor written (drawn by hand) becomes a marking when a rule of the
/// profile writes it, else stays the MIDI's own. Whether anything changed, with the store.
pub fn pull(r: &Rendering, store: &Store, gen: &[Event], midi: &[Event]) -> (Store, bool) { pull_in(r, store, gen, midi, &|_| true) }

/// pull, the MIDI's changes taken in only where `within` says (by ppq: Pull from MIDI on a
/// selection); elsewhere the store as it is
pub fn pull_in(r: &Rendering, store: &Store, gen: &[Event], midi: &[Event], within: &dyn Fn(i64) -> bool) -> (Store, bool) {
    let tagged = render_tagged(r, store);
    let key = |e: &Event| (e.ppq, e.cc, e.chan, e.v, e.shape);
    let mut claimed = vec![false; midi.len()];
    let mut status: Vec<Option<usize>> = vec![None; tagged.len()];          // (the MIDI event that has it)
    for (k, t) in tagged.iter().enumerate() {
        if let Some(m) = (0..midi.len()).find(|&m| !claimed[m] && key(&midi[m]) == key(&t.e)) { claimed[m] = true; status[k] = Some(m); }
    }
    let mut events: Vec<Option<Event>> = store.events.iter().cloned().map(Some).collect();
    let mut changed = false;
    let mut gen_left: Vec<Event> = gen.to_vec();
    let mut in_gen = |e: &Event| match gen_left.iter().position(|g| key(g) == key(e)) { Some(i) => { gen_left.remove(i); true } None => false };
    for (k, t) in tagged.iter().enumerate() {
        if status[k].is_some() { in_gen(&t.e); continue; }
        // (another value at its place: changed by hand)
        let at = (0..midi.len()).find(|&m| !claimed[m] && midi[m].ppq == t.e.ppq && midi[m].cc == t.e.cc && midi[m].chan == t.e.chan);
        if let Some(m) = at {
            claimed[m] = true;
            if !t.reset && within(t.e.ppq) {
                if let (Some(back), Some(Some(se))) = (read_back(r, &store.lanes, &midi[m]), events.get(t.origin)) {
                    if back.cc == se.cc {
                        let new = Event { cc: se.cc, chan: se.chan, ppq: se.ppq, v: back.v, shape: midi[m].shape };
                        if new != *se { events[t.origin] = Some(new); changed = true; }
                    } else {
                        // (another lane's marking, on a controller the two share: this one's not there, that one's in
                        // force from there, when not already)
                        let new = Event { v: 0, shape: 0, ..se.clone() };
                        let at = se.ppq;
                        if new != *se { events[t.origin] = Some(new); changed = true; }
                        let before = store.events.iter().filter(|e| e.cc == back.cc && e.chan == back.chan && e.ppq <= at).last();
                        let same = match (r, before) {
                            (Rendering::Rules(rules), Some(b)) => rules.marking_of(b).is_some() && rules.marking_of(b) == rules.marking_of(&back),
                            _ => false,
                        };
                        if !same { events.push(Some(Event { ppq: at, ..back })); changed = true; }
                    }
                }
            }
            continue;
        }
        // (gone: taken out by hand if it was written)
        if !t.reset && in_gen(&t.e) && within(t.e.ppq) {
            if events[t.origin].take().is_some() { changed = true; }
        }
    }
    // (an fp drawn by hand: its rule's value, then what follows it, within a quarter: as the editor writes one)
    if let (Rendering::Rules(rules), Some(dyn_lane)) = (r, store.lanes.iter().copied().find(|c| !READ_CCS.contains(c))) {
        if let Some((cc, v, after)) = rules.fp.filter(|f| f.1 != f.2) {
            let mut own: Vec<usize> = (0..midi.len()).filter(|&m| midi[m].cc == cc).collect();
            own.sort_by_key(|&m| (midi[m].chan, midi[m].ppq));
            let mut i = 0;
            while i < own.len() {
                let first = &midi[own[i]];
                // (held: the same value again, a ramp from it)
                let hold = own.get(i + 1).filter(|&&m| midi[m].v == v && midi[m].chan == first.chan);
                let last = i + 1 + usize::from(hold.is_some());
                let end = own.get(last).filter(|&&m| midi[m].v == after && midi[m].chan == first.chan && midi[m].ppq - first.ppq <= 960);
                let (true, Some(&end)) = (first.v == v, end) else { i += 1; continue };
                if (i..=last).any(|k| claimed[own[k]] || gen.iter().any(|g| key(g) == key(&midi[own[k]]))) || !within(first.ppq) { i += 1; continue }
                let held = hold.map_or(first.ppq + (midi[end].ppq - first.ppq) / 2, |&m| midi[m].ppq);
                for (ppq, v, shape) in [(first.ppq, 127, 0), (held, 127, 1), (midi[end].ppq, 49, midi[end].shape)] {
                    events.push(Some(Event { cc: dyn_lane, chan: first.chan, ppq, v, shape }));
                }
                for k in i..=last { claimed[own[k]] = true }
                changed = true;
                i = last + 1;
            }
        }
    }
    // (the MIDI's events neither rendered nor written: drawn by hand)
    for (m, e) in midi.iter().enumerate() {
        if claimed[m] || in_gen(e) || !within(e.ppq) { continue; }
        if let Some(back) = read_back(r, &store.lanes, e) { events.push(Some(back)); changed = true; }
    }
    let mut out: Vec<Event> = events.into_iter().flatten().collect();
    out.sort_by(|a, b| (a.ppq, a.cc, a.chan).cmp(&(b.ppq, b.cc, b.chan)));
    (Store { lanes: store.lanes.clone(), events: out }, changed)
}

/// the profiles there are: the editor's own (read-only) then the user's, by name (case aside); a
/// user profile named as one of the editor's is left out, as P.list does
#[derive(Default)]
pub struct Profiles {
    list: Vec<(String, Listed)>,
}

impl Profiles {
    /// the profiles in the editor's folder and the user's (their .json files), as MIDI Setup lists
    /// them (profile_files::list)
    pub fn read(factory: &Path, user: &Path) -> Profiles {
        let list = crate::profile_files::list(&factory.to_string_lossy(), &user.to_string_lossy()).into_iter()
            .map(|l| (String::from_utf8_lossy(&crate::profile_files::lower(&l.profile.name)).into_owned(), l)).collect();
        Profiles { list }
    }

    /// each with its file, in that order
    pub fn all(&self) -> impl Iterator<Item = &Listed> { self.list.iter().map(|e| &e.1) }
    /// a profile by name (case aside, as P.find: ASCII letters), with its file
    pub fn listed(&self, name: &str) -> Option<&Listed> {
        let key = name.to_ascii_lowercase();
        self.list.iter().find(|e| e.0 == key).map(|e| &e.1)
    }

    /// ...and whether it's one of the editor's own
    pub fn find(&self, name: &str) -> Option<(&Profile, bool)> { self.listed(name).map(|l| (&l.profile, l.factory)) }

    /// how much shorter an instrument whose profile is `name` plays its staccato notes
    /// (shorten_factors); none for None or a profile not found
    pub fn shorten(&self, name: Option<&str>) -> Vec<(i64, f64)> {
        let Some(name) = name.filter(|n| !n.trim().is_empty()) else { return Vec::new() };
        self.find(name).map_or(Vec::new(), |(p, _)| own_codes(|own| shorten_factors(p, own)))
    }

    /// the tremolos an instrument whose profile is `name` plays as repeated notes (repeat_rates)
    pub fn repeats(&self, name: Option<&str>) -> Vec<(i64, f64)> {
        name.filter(|n| !n.trim().is_empty()).and_then(|n| self.find(n)).map_or(Vec::new(), |p| repeat_rates(p.0))
    }

    /// how an instrument whose profile is `name` (None: none kept) renders
    pub fn rendering(&self, name: Option<&str>) -> Rendering {
        let Some(name) = name.filter(|n| !n.trim().is_empty()) else { return Rendering::Nothing };
        self.find(name).map_or(Rendering::Nothing, |(p, _)| own_codes(|own| Rendering::Rules(Rules::of(p, own))))
    }
    /// ...on its track: the profile as a plugin there has it played (by_plugin.rs: its dynamics where the plugin
    /// sends them)
    pub fn rendering_on(&self, name: Option<&str>, h: &dyn score_host::Host, track: score_host::Track) -> Rendering {
        let Some(name) = name.filter(|n| !n.trim().is_empty()) else { return Rendering::Nothing };
        self.find(name).map_or(Rendering::Nothing, |(p, _)| {
            let p = crate::by_plugin::as_played(h, track, p);
            own_codes(|own| Rendering::Rules(Rules::of(&p, own)))
        })
    }
    /// the `dynamics_from` of every profile there is (what a track's reading depends on: collect.rs)
    pub fn dynamics_from(&self) -> Vec<crate::by_plugin::DynamicsFrom> {
        let mut v: Vec<_> = self.all().filter_map(|l| crate::by_plugin::DynamicsFrom::of(&l.profile)).collect();
        v.dedup();
        v
    }
    /// the profiles given to instruments the first time they're seen (`given_to`), in the list's order: each's name
    pub fn given_to(&self) -> Vec<(Vec<u8>, crate::by_plugin::GivenTo)> {
        self.all().filter_map(|l| Some((l.profile.name.clone(), crate::by_plugin::GivenTo::of(&l.profile)?))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles;

    fn ev(cc: i64, chan: i64, ppq: i64, v: i64, shape: i64) -> Event { Event { cc, chan, ppq, v, shape } }
    fn own() -> Profile {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("profiles/codes.json");
        profiles::from_json(&std::fs::read(path).unwrap()).unwrap()
    }
    fn user() -> Profile {
        profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Strings","version":1,"rules":{
            "dyn_source":{"type":"cc","cc":1},
            "pp":{"type":"cc","cc":1,"value":20},"f":{"type":"cc","cc":1,"value":100},
            "staccato":{"type":"cc","cc":32,"value":1},"staccatissimo":{"type":"cc","cc":32,"value":2},
            "pizzicato":{"type":"cc","cc":40,"value":127},"col_legno":{"type":"cc","cc":41,"value":127},
            "arco":{"type":"cc","cc":40,"value":0},
            "tenuto":{"type":"keyswitch","note":24},"slur":{"type":"cc","cc":68,"value":127}}}"#).unwrap()
    }

    #[test]
    fn modes() {
        assert_eq!(Mode::of(None), Mode::Bi);
        assert_eq!(Mode::of(Some("off")), Mode::Off);
        assert!(Mode::Push.pushes() && !Mode::Push.pulls() && Mode::Bi.pushes() && Mode::Pull.pulls() && !Mode::Off.pushes());
    }

    #[test]
    fn identity_and_nothing() {
        let st = Store { lanes: vec![11, 15], events: vec![ev(15, 0, 0, 3, 0), ev(11, 0, 0, 80, 1)] };
        assert_eq!(render(&Rendering::Identity, &st), st.events);
        assert!(render(&Rendering::Nothing, &st).is_empty());
    }

    #[test]
    fn through_a_user_profile() {
        let r = Rendering::Rules(Rules::of(&user(), &own()));
        let mut lanes = READ_CCS.to_vec();
        lanes.push(11);
        let st = Store { lanes, events: vec![
            // a staccato, then staccatissimo, then the lane at rest; on voice 2's channel too
            ev(15, 0, 0, 3, 0), ev(15, 0, 960, 4, 0), ev(15, 0, 1920, 0, 0), ev(15, 1, 0, 3, 0),
            // pizz. then col legno (another controller: the first back to 0), then arco (pizz.'s at 0)
            ev(18, 0, 0, 12, 0), ev(18, 0, 960, 15, 0), ev(18, 0, 1920, 0, 0),
            // a tenuto: a keyswitch rule (phase 3): nothing
            ev(24, 0, 0, 1, 0),
            // a slur as the editor writes it (CC19 = 1, the codes' file says 127): the profile's
            ev(19, 0, 0, 1, 0), ev(19, 0, 960, 0, 0),
            // pp, a ramp to f, and a value between (the lanes' mp, 64: between pp 33 and f 96)
            ev(11, 0, 0, 33, 1), ev(11, 0, 960, 96, 0), ev(11, 0, 480, 64, 0),
        ] };
        let out = render(&r, &st);
        let has = |e: Event| out.contains(&e);
        assert!(has(ev(32, 0, 0, 1, 0)) && has(ev(32, 0, 960, 2, 0)) && has(ev(32, 0, 1920, 0, 0)), "{out:?}");
        assert!(has(ev(32, 1, 0, 1, 0)), "voice 2's channel kept");
        assert!(has(ev(40, 0, 0, 127, 0)) && has(ev(40, 0, 960, 0, 0)) && has(ev(41, 0, 960, 127, 0)), "{out:?}");
        assert!(has(ev(41, 0, 1920, 0, 0)) && has(ev(40, 0, 1920, 0, 0)), "col legno off, arco's own value");
        assert!(!out.iter().any(|e| e.cc == 24), "a keyswitch rule writes nothing yet");
        assert!(has(ev(68, 0, 0, 127, 0)) && has(ev(68, 0, 960, 0, 0)), "a one-marking lane: on at any value");
        assert!(has(ev(1, 0, 0, 20, 1)) && has(ev(1, 0, 960, 100, 0)), "the levels mapped, the ramp's shape kept");
        let mid = out.iter().find(|e| e.cc == 1 && e.ppq == 480).unwrap();
        assert!(mid.v > 20 && mid.v < 100, "between the levels: {}", mid.v);
        assert!(!out.iter().any(|e| e.cc == 11 || e.cc == 15 || e.cc == 18), "nothing in the lanes' own encoding");
    }

    #[test]
    fn profiles_found_by_name() {
        let factory = Path::new("");
        let dir = std::env::temp_dir().join(format!("score_link_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("strings.json"), br#"{"format":"ScoreEditor MIDI profile","name":"Strings","version":1,"rules":{}}"#).unwrap();
        let ps = Profiles::read(factory, &dir);
        assert!(matches!(ps.rendering(Some("STRINGS")), Rendering::Rules(_)));
        assert_eq!(ps.rendering(Some("Gone")), Rendering::Nothing, "a profile not found");
        assert_eq!(ps.rendering(None), Rendering::Nothing, "None");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_midi_read_back() {
        let mut lanes = READ_CCS.to_vec();
        lanes.push(11);
        let store = Store { lanes: lanes.clone(), events: vec![ev(11, 0, 0, 80, 0), ev(15, 0, 960, 3, 0), ev(15, 0, 1920, 0, 0)] };

        // the lanes as they are: the MIDI is the store's encoding
        let gen = render(&Rendering::Identity, &store);
        // (the dynamic changed by hand to 70, the staccato taken out, a tenuto drawn, a CC1 swell)
        let midi = vec![ev(11, 0, 0, 70, 0), ev(15, 0, 1920, 0, 0), ev(24, 0, 480, 1, 0), ev(1, 0, 0, 40, 0)];
        let (got, changed) = pull(&Rendering::Identity, &store, &gen, &midi);
        assert!(changed);
        assert_eq!(got.events, vec![ev(11, 0, 0, 70, 0), ev(24, 0, 480, 1, 0), ev(15, 0, 1920, 0, 0)], "the swell stays the MIDI's own");
        // nothing changed: nothing
        assert!(!pull(&Rendering::Identity, &store, &gen, &gen).1);
        // an edit made while the MIDI wasn't written (not in gen): kept though the MIDI hasn't it
        let (got, _) = pull(&Rendering::Identity, &store, &[], &[]);
        assert_eq!(got.events.len(), 3);

        // a user profile: read back through its rules
        let r = Rendering::Rules(Rules::of(&user(), &own()));
        let gen = render(&r, &store);
        assert!(gen.contains(&ev(32, 0, 960, 1, 0)) && gen.contains(&ev(32, 0, 1920, 0, 0)));
        // (staccatissimo drawn instead at 960: CC32 = 2; a pizz. drawn at 480: CC40 = 127)
        let mut midi: Vec<Event> = gen.iter().filter(|e| !(e.cc == 32 && e.ppq == 960)).cloned().collect();
        midi.push(ev(32, 0, 960, 2, 0));
        midi.push(ev(40, 0, 480, 127, 0));
        let (got, changed) = pull(&r, &store, &gen, &midi);
        assert!(changed);
        assert!(got.events.contains(&ev(15, 0, 960, 4, 0)), "the staccato now staccatissimo: {:?}", got.events);
        assert!(got.events.contains(&ev(18, 0, 480, 12, 0)), "the pizz. drawn: a marking");
        assert!(got.events.contains(&ev(15, 0, 1920, 0, 0)), "the lane's rest kept");
        // the dynamic changed by hand on the profile's controller: back as the lanes' value
        let mut midi = gen.clone();
        for e in midi.iter_mut().filter(|e| e.cc == 1) { e.v = 100 }      // (the profile's f)
        let (got, _) = pull(&r, &store, &gen, &midi);
        assert!(got.events.contains(&ev(11, 0, 0, 96, 0)), "f, the lanes' 96: {:?}", got.events);
        // None: the MIDI can't be read back
        let (got, changed) = pull(&Rendering::Nothing, &store, &[], &[ev(15, 0, 0, 3, 0)]);
        assert!(!changed && got == store);
    }
    #[test]
    fn keyswitches_from_the_markings() {
        let user = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Strings","version":1,"rules":{
            "ord":{"type":"keyswitch","note":23},"staccato":{"type":"keyswitch","note":24,"velocity":90,"channel":2},
            "staccatissimo":{"type":"cc","cc":32,"value":2},"slur":{"type":"keyswitch","note":26},
            "pizzicato":{"type":"keyswitch","note":28},"arco":{"type":"keyswitch","note":29}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&user, &own()));
        let mut lanes = READ_CCS.to_vec();
        lanes.push(11);
        // eight quarters: staccato on the 2nd and 3rd, a slur over the 5th and 6th, the 7th both
        // staccato and slurred, the 8th ordinary; the lanes' events a tick before their notes
        let st = Store { lanes, events: vec![
            ev(15, 0, 959, 3, 0), ev(15, 0, 2879, 0, 0),
            ev(19, 0, 3839, 1, 0), ev(19, 0, 6719, 0, 0),
            ev(15, 0, 5759, 3, 0), ev(15, 0, 6719, 0, 0),
            ev(11, 0, 0, 80, 0),
        ] };
        let notes: Vec<(i64, i64)> = (0..8).map(|k| (k * 960, 0)).chain([(960, 0)]).collect();   // (and a chord on the 2nd)
        let got: Vec<(i64, i64)> = keyswitches(&r, &st, &notes).iter().map(|n| (n.ppq, n.ks.pitch)).collect();
        // (the 1st: ord., where the library starts; the 2nd staccato, the 3rd as well: none; the
        // 4th ord.; the 5th the slur's, the 6th none; the 7th staccato (before the slur: the
        // profile's order); the 8th ord.)
        assert_eq!(got, vec![(0, 23), (959, 24), (2879, 23), (3839, 26), (5759, 24), (6719, 23)], "{got:?}");
        let k = keyswitches(&r, &st, &notes).into_iter().find(|n| n.ks.pitch == 24).unwrap().ks;
        assert_eq!((k.vel, k.chan), (90, 1), "its velocity, channel 2 as 1");
        // a note entered after the staccatos, the lane left on: still staccato, no keyswitch; one
        // entered after the lane rests: ord.
        let st2 = Store { lanes: st.lanes.clone(), events: vec![ev(15, 0, 959, 3, 0)] };
        let got: Vec<(i64, i64)> = keyswitches(&r, &st2, &[(0, 0), (960, 0), (1920, 0)]).iter().map(|n| (n.ppq, n.ks.pitch)).collect();
        assert_eq!(got, vec![(0, 23), (959, 24)]);
        // voice 2's own lane: its notes', not voice 1's
        let st3 = Store { lanes: st.lanes.clone(), events: vec![ev(15, 1, 959, 3, 0)] };
        let got: Vec<(i64, i64)> = keyswitches(&r, &st3, &[(960, 0)]).iter().map(|n| (n.ppq, n.ks.pitch)).collect();
        assert_eq!(got, vec![(959, 23)], "voice 1's note isn't voice 2's staccato");
        let got: Vec<(i64, i64)> = keyswitches(&r, &st3, &[(960, 1)]).iter().map(|n| (n.ppq, n.ks.pitch)).collect();
        assert_eq!(got, vec![(959, 24)]);
        // pizz. then arco (its own keyswitch)
        let st4 = Store { lanes: st.lanes.clone(), events: vec![ev(18, 0, 0, 12, 0), ev(18, 0, 959, 0, 0)] };
        let got: Vec<(i64, i64)> = keyswitches(&r, &st4, &[(0, 0), (960, 0)]).iter().map(|n| (n.ppq, n.ks.pitch)).collect();
        assert_eq!(got, vec![(0, 28), (959, 29)]);
        assert_eq!(keyswitch_pitches(&r), vec![23, 24, 26, 28, 29]);
        assert!(keyswitches(&Rendering::Identity, &st, &notes).is_empty() && keyswitch_pitches(&Rendering::Nothing).is_empty());
        // no ord. rule: an ordinary note keeps what's in force
        let user = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"S","version":1,"rules":{"staccato":{"type":"keyswitch","note":24}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&user, &own()));
        let got: Vec<(i64, i64)> = keyswitches(&r, &st, &notes).iter().map(|n| (n.ppq, n.ks.pitch)).collect();
        assert_eq!(got, vec![(959, 24)]);
    }

    #[test]
    fn keyswitches_read_back() {
        use std::collections::HashSet;
        let user = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Strings","version":1,"rules":{
            "ord":{"type":"keyswitch","note":23},"staccato":{"type":"keyswitch","note":24},"slur":{"type":"keyswitch","note":26}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&user, &own()));
        let mut lanes = READ_CCS.to_vec();
        lanes.push(11);
        // a staccato on two notes (one keyswitch: latching), at rest from 1920
        let store = Store { lanes, events: vec![ev(15, 0, 0, 3, 0), ev(15, 0, 960, 3, 0), ev(15, 0, 1920, 0, 0)] };
        // (its notes: at 0, 960, 1920; the keyswitches before them: the staccato's at 0, the 1st
        // note's own place, ord.'s a tick before the 3rd)
        let played = [(0, 0), (960, 0), (1920, 0)];
        let written: HashSet<String> = ["0:24".to_string(), "1919:23".to_string(), "4000:24".to_string()].into_iter().collect();
        let all = |_: i64| true;
        // as written: nothing; the editor's 4000:24 (an edit made in Off took its marking) kept as the editor's
        let (got, changed, now) = pull_keyswitches(&r, &store, &written, &[(0, 24), (1919, 23), (4000, 24)], &played, &all);
        assert!(!changed && got == store, "{:?}", got.events);
        assert_eq!(now, vec!["0:24", "1919:23", "4000:24"]);
        // the staccato's keyswitch deleted by hand: the staccato gone, both notes' (its run)
        let (got, changed, now) = pull_keyswitches(&r, &store, &written, &[(1919, 23)], &played, &all);
        assert!(changed);
        assert_eq!(got.events, vec![ev(15, 0, 1920, 0, 0)]);
        assert_eq!(now, vec!["1919:23"]);
        // a staccato's keyswitch drawn at 2880: a staccato there
        let (got, _, _now) = pull_keyswitches(&r, &store, &written, &[(0, 24), (1919, 23), (2880, 24)], &played, &all);
        assert!(got.events.contains(&ev(15, 0, 2880, 3, 0)), "{:?}", got.events);
        // ord. drawn at 480: the staccato in force ends there
        let (got, _, _) = pull_keyswitches(&r, &store, &written, &[(0, 24), (480, 23), (1919, 23)], &played, &all);
        assert!(got.events.contains(&ev(15, 0, 480, 0, 0)), "{:?}", got.events);
        // a slur's keyswitch drawn: its one-marking lane on (1, as the editor writes it)
        let (got, _, _) = pull_keyswitches(&r, &store, &written, &[(0, 24), (1919, 23), (3000, 26)], &played, &all);
        assert!(got.events.contains(&ev(19, 0, 3000, 1, 0)), "{:?}", got.events);
        // outside the span: nothing taken
        let (_, changed, _) = pull_keyswitches(&r, &store, &written, &[(1919, 23)], &played, &|p| p > 100);
        assert!(!changed);
        // the lanes as they are: no keyswitches to read
        let (got, changed, _) = pull_keyswitches(&Rendering::Identity, &store, &written, &[(2880, 24)], &played, &all);
        assert!(!changed && got == store);
    }
    #[test]
    fn ord_as_a_cc_rule() {
        // (a library switching articulations on one controller: CC32, 1 staccato, 0 ord.)
        let user = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Clarinet","version":1,"rules":{
            "ord":{"type":"cc","cc":32,"value":0},"staccato":{"type":"cc","cc":32,"value":1},
            "tenuto":{"type":"cc","cc":33,"value":127}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&user, &own()));
        let mut lanes = READ_CCS.to_vec();
        lanes.push(11);
        let st = Store { lanes: lanes.clone(), events: vec![ev(15, 0, 959, 3, 0), ev(15, 0, 1919, 3, 0), ev(15, 0, 2879, 0, 0)] };
        assert_eq!(render(&r, &st), vec![ev(32, 0, 959, 1, 0), ev(32, 0, 1919, 1, 0), ev(32, 0, 2879, 0, 0)], "ord.'s value on the staccato's controller, once");
        // ord. on another controller than the marking's: the marking's 0 and ord.'s value
        let user = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Clarinet","version":1,"rules":{
            "ord":{"type":"cc","cc":40,"value":5},"staccato":{"type":"cc","cc":32,"value":1}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&user, &own()));
        let out = render(&r, &st);
        assert!(out.contains(&ev(32, 0, 2879, 0, 0)) && out.contains(&ev(40, 0, 2879, 5, 0)), "{out:?}");
        // no ord. rule: as before
        let user = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Clarinet","version":1,"rules":{
            "staccato":{"type":"cc","cc":32,"value":1}}}"#).unwrap();
        let out = render(&Rendering::Rules(Rules::of(&user, &own())), &st);
        assert_eq!(out.last(), Some(&ev(32, 0, 2879, 0, 0)));
    }
    #[test]
    fn program_changes_as_keyswitches() {
        use std::collections::HashSet;
        // (a library with an articulation a program: 5 legato, 2 staccato, 1 ord.)
        let user = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"P","version":1,"rules":{
            "ord":{"type":"program","program":1},"staccato":{"type":"program","program":2},"slur":{"type":"program","program":5}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&user, &own()));
        let mut lanes = READ_CCS.to_vec();
        lanes.push(11);
        let st = Store { lanes, events: vec![ev(15, 0, 959, 3, 0), ev(15, 0, 1919, 0, 0)] };
        let notes = [(0, 0), (960, 0), (1920, 0)];
        let got: Vec<(i64, i64)> = keyswitches(&r, &st, &notes).iter().map(|n| (n.ppq, n.ks.pitch - PROGRAM)).collect();
        assert_eq!(got, vec![(0, 0), (959, 1), (1919, 0)], "programs 1, 2, 1 (0-based 0, 1, 0)");
        assert!(keyswitches(&r, &st, &notes).iter().all(|n| n.ks.is_program()));
        assert!(keyswitch_pitches(&r).is_empty(), "no note is a keyswitch: none left out of the score");
        // a program change set by hand (5, the slur's) before the 3rd note: a slur there
        let written: HashSet<String> = ["0:128".to_string(), "959:129".to_string(), "1919:128".to_string()].into_iter().collect();
        let (got, changed, _) = pull_keyswitches(&r, &st, &written, &[(0, 128), (959, 129), (1919, 128), (1919, 132)], &notes, &|_| true);
        assert!(changed && got.events.contains(&ev(19, 0, 1919, 1, 0)), "{:?}", got.events);
    }
    #[test]
    fn fp_and_sfz_through_a_profile() {
        let user = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Br","version":1,"rules":{
            "dyn_source":{"type":"cc","cc":1},"p":{"type":"cc","cc":1,"value":40},"f":{"type":"cc","cc":1,"value":100},
            "fff":{"type":"cc","cc":1,"value":120},"fp":{"type":"cc","cc":1,"value":110,"after":30},
            "accent":{"type":"cc","cc":40,"value":1},"sfz":{"type":"cc","cc":40,"value":2}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&user, &own()));
        let mut lanes = READ_CCS.to_vec();
        lanes.push(11);
        // an fp at 0 (127, held to 240, p at 480), then fff at 1920 (127 alone: not an fp)
        let st = Store { lanes: lanes.clone(), events: vec![ev(11, 0, 0, 127, 0), ev(11, 0, 240, 127, 1), ev(11, 0, 480, 49, 0), ev(11, 0, 1920, 127, 0)] };
        let out = render(&r, &st);
        assert_eq!(out, vec![ev(1, 0, 0, 110, 0), ev(1, 0, 240, 110, 1), ev(1, 0, 480, 30, 0), ev(1, 0, 1920, 120, 0)], "the fp's value, held, then its after; fff its level");
        // an accent and an sfz (an accent's value where an sfz marking is)
        let st = Store { lanes, events: vec![ev(25, 0, 959, 8, 0), ev(25, 0, 1919, 0, 0), ev(25, 0, 2879, 8, 0), ev(25, 0, 3839, 0, 0)] };
        let out = render(&r.with_sfz(vec![2880]), &st);
        assert!(out.contains(&ev(40, 0, 959, 1, 0)) && out.contains(&ev(40, 0, 2879, 2, 0)), "{out:?}");
        let out = render(&r, &st);
        assert!(!out.iter().any(|e| e.v == 2), "no sfz marking: an accent: {out:?}");
    }
    #[test]
    fn fp_and_sfz_read_back() {
        let user = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Br","version":1,"rules":{
            "dyn_source":{"type":"cc","cc":1},"p":{"type":"cc","cc":1,"value":40},"f":{"type":"cc","cc":1,"value":100},
            "fp":{"type":"cc","cc":1,"value":110,"after":30},
            "accent":{"type":"cc","cc":40,"value":1},"sfz":{"type":"cc","cc":40,"value":2}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&user, &own()));
        let mut lanes = READ_CCS.to_vec();
        lanes.push(11);
        let st = Store { lanes, events: Vec::new() };
        let midi = [ev(1, 0, 0, 110, 0), ev(1, 0, 480, 30, 0), ev(1, 0, 1920, 100, 0), ev(40, 0, 2879, 2, 0), ev(40, 0, 3839, 0, 0)];
        let (got, changed) = pull(&r, &st, &[], &midi);
        assert!(changed);
        assert_eq!(got.events, vec![ev(11, 0, 0, 127, 0), ev(11, 0, 240, 127, 1), ev(11, 0, 480, 49, 0), ev(11, 0, 1920, 96, 0),
                                    ev(25, 0, 2879, 8, 0), ev(25, 0, 3839, 0, 0)]);
        assert_eq!(sfz_drawn(&r, &midi, &[]), vec![2879]);
        // (as written, nothing drawn: nothing taken)
        let gen = render(&r, &got);
        assert!(!pull(&r, &got, &gen, &gen).1);
        let keys = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"K","version":1,"rules":{
            "accent":{"type":"keyswitch","note":24},"sfz":{"type":"keyswitch","note":25}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&keys, &own()));
        let (got, changed, _) = pull_keyswitches(&r, &st, &Default::default(), &[(959, 25), (960, 60)], &[(960, 0)], &|_| true);
        assert!(changed && got.events == vec![ev(25, 0, 959, 8, 0)], "{:?}", got.events);
        assert_eq!(sfz_drawn(&r, &[], &[(959, 25), (960, 60)]), vec![959]);
    }
    #[test]
    fn tremolos_by_the_profile() {
        let of = |rules: &str| profiles::from_json(format!(r#"{{"format":"ScoreEditor MIDI profile","name":"T","version":1,"rules":{{{rules}}}}}"#).as_bytes()).unwrap();
        let p = of(r#""tremolo_1":{"type":"repeat","rate":"8ths"},"tremolo_2":{"type":"cc","cc":40,"value":9},"tremolo_unmeasured":{"type":"repeat","rate":"unmeasured"}"#);
        assert_eq!(repeat_rates(&p), vec![(1, 0.5), (3, 0.0)], "three strokes: the unmeasured one's rule");
        let p = of(r#""tremolo_unmeasured":{"type":"keyswitch","note":30}"#);
        let r = Rendering::Rules(Rules::of(&p, &own()));
        let st = Store { lanes: vec![11, 102], events: vec![ev(102, 0, 0, 3, 0)] };
        assert_eq!(keyswitches(&r, &st, &[(0, 0)]).iter().map(|n| n.ks.pitch).collect::<Vec<_>>(), vec![30]);
    }
    /// tremolo_switch: the editor's switch to the MIDI as it is, fingered ones too, and back; no rule of the
    /// profile's for them used, nor repeated notes
    #[test]
    fn the_tremolo_switch_as_it_is() {
        let of = |settings: &str| profiles::from_json(format!(r#"{{"format":"ScoreEditor MIDI profile","name":"T","version":1,"settings":{settings},"rules":{{
            "tremolo_1":{{"type":"repeat","rate":"8ths"}},"tremolo_2":{{"type":"cc","cc":40,"value":9}},"tremolo_3":{{"type":"keyswitch","note":30}}}}}}"#).as_bytes()).unwrap();
        let p = of(r#"{"tremolo_switch":true}"#);
        assert!(repeat_rates(&p).is_empty());
        let r = Rendering::Rules(Rules::of(&p, &own()));
        let st = Store { lanes: vec![11, 102], events: vec![ev(102, 0, 0, 1, 0), ev(102, 0, 480, 2, 0), ev(102, 1, 480, 5, 0), ev(102, 0, 960, 3, 0), ev(102, 0, 1440, 0, 0)] };
        assert_eq!(render(&r, &st), st.events);
        assert!(keyswitches(&r, &st, &[(0, 0), (960, 0)]).is_empty());
        assert_eq!(read_back(&r, &st.lanes, &ev(102, 0, 0, 6, 0)), Some(ev(102, 0, 0, 6, 0)));
        assert_eq!(read_back(&r, &[11], &ev(102, 0, 0, 6, 0)), None, "not a lane of the store's");
        // (without it: the profile's rules)
        let r = Rendering::Rules(Rules::of(&of("{}"), &own()));
        assert_eq!(render(&r, &st), vec![ev(40, 0, 480, 9, 0), ev(40, 0, 960, 0, 0)]);
    }

    /// A profile with the settings of a plugin that reads the lanes' own encoding (NotePerformerBridge's
    /// NotePerformer.json, its rules as the editor's own once were): its MIDI is what the lanes as they are made, event
    /// for event, before profiles; and read back so
    #[test]
    fn a_profile_of_the_lanes_own_plays_as_they_did() {
        let p = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Lanes","version":1,
            "settings":{"note_timing":true,"other_values":true,"tremolo_switch":true},"rules":{
            "accent":{"cc":25,"type":"cc","value":8},"arco":{"cc":18,"type":"cc","value":0},"bucket_mute":{"cc":16,"type":"cc","value":52},
            "col_legno":{"cc":18,"type":"cc","value":15},"con_sord":{"cc":16,"type":"cc","value":55},"cup_mute":{"cc":16,"type":"cc","value":51},
            "dyn_source":{"cc":11,"type":"cc"},"f":{"cc":11,"type":"cc","value":96},"ff":{"cc":11,"type":"cc","value":112},
            "fff":{"cc":11,"type":"cc","value":127},"flutter":{"cc":18,"type":"cc","value":17},"fp":{"after":49,"cc":11,"type":"cc","value":127},
            "hairpin":{"cc":11,"ramp":true,"type":"cc"},"harmon_mute":{"cc":16,"type":"cc","value":53},"harmonics":{"cc":18,"type":"cc","value":16},
            "let_ring":{"cc":103,"type":"cc","value":1},"marcato":{"cc":25,"type":"cc","value":9},"mf":{"cc":11,"type":"cc","value":80},
            "molto_vib":{"cc":20,"type":"cc","value":18},"mp":{"cc":11,"type":"cc","value":64},"open":{"cc":16,"type":"cc","value":0},
            "p":{"cc":11,"type":"cc","value":49},"pedal":{"cc":64,"type":"cc","value":127},"pizzicato":{"cc":18,"type":"cc","value":12},
            "plunger":{"cc":16,"type":"cc","value":54},"portamento":{"cc":111,"type":"cc","value":1},"pp":{"cc":11,"type":"cc","value":33},
            "ppp":{"cc":11,"type":"cc","value":16},"senza_vib":{"cc":20,"type":"cc","value":6},"sfz":{"cc":25,"type":"cc","value":8},
            "slur":{"cc":19,"type":"cc","value":1},"snap_pizz":{"cc":18,"type":"cc","value":14},
            "staccatissimo":{"cc":15,"length":25,"type":"shorten","value":4},"staccato":{"cc":15,"length":50,"type":"shorten","value":3},
            "straight_mute":{"cc":16,"type":"cc","value":50},"sul_pont":{"cc":18,"type":"cc","value":70},"sul_tasto":{"cc":18,"type":"cc","value":19},
            "tenuto":{"cc":24,"type":"cc","value":1},"tremolo_1":{"rate":"8ths","type":"repeat"},"tremolo_2":{"rate":"16ths","type":"repeat"},
            "tremolo_3":{"rate":"32nds","type":"repeat"},"tremolo_unmeasured":{"rate":"unmeasured","type":"repeat"},"vibrato":{"cc":20,"type":"cc","value":5}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&p, &own()));
        let lanes = vec![11, 15, 16, 18, 19, 20, 24, 25, 64, 102, 103, 111];
        // (every lane's values, a marking's or not, both voices; a hairpin, an fp, a level between two; a half pedal)
        let mut events = vec![
            ev(11, 0, 0, 33, 1), ev(11, 0, 960, 96, 0), ev(11, 0, 1920, 127, 0), ev(11, 0, 1935, 127, 1), ev(11, 0, 2400, 49, 0), ev(11, 0, 3000, 71, 0),
            ev(11, 1, 0, 80, 0), ev(11, 0, 3840, 81, 0),
        ];
        let mut t = 0;
        for (cc, values) in [(15, &[3, 4, 0, 2][..]), (16, &[50, 51, 52, 53, 54, 55, 0, 7]), (18, &[12, 14, 15, 16, 17, 19, 70, 0, 7]), (19, &[1, 0]),
                             (20, &[5, 6, 18, 0, 40]), (24, &[1, 0]), (25, &[8, 9, 0]), (64, &[127, 90, 0]), (102, &[1, 2, 3, 0, 4, 5, 6, 0]),
                             (103, &[1, 0]), (111, &[1, 0])] {
            for &v in values {
                t += 120;
                events.push(ev(cc, 0, t, v, 0));
                events.push(ev(cc, 1, t + 7, v, 0));
            }
        }
        let st = Store { lanes: lanes.clone(), events };
        let sorted = |mut v: Vec<Event>| { v.sort_by_key(|e| (e.ppq, e.cc, e.chan, e.v)); v };
        assert_eq!(sorted(render(&r, &st)), sorted(render(&Rendering::Identity, &st)));
        // (each event drawn in the MIDI by hand read back as a marking that writes it again: as it was, but a slur's,
        // read as the codes' own value)
        for e in &st.events {
            let back = read_back(&r, &lanes, e).unwrap_or_else(|| panic!("not read back: {e:?}"));
            assert!(back == *e || (e.cc == 19 && back.v == 127), "{e:?}: {back:?}");
            let again = Store { lanes: lanes.clone(), events: vec![back] };
            assert_eq!(render(&r, &again).last(), Some(e), "written again as it was");
        }
        assert!(repeat_rates(&p).is_empty() && Rules::of(&p, &own()).note_timing);
        // (the one value written otherwise: a slur drawn by hand as 127, the codes' own slur, sent as the profile's,
        // 1, as the editor writes slurs; on either way)
        let slur = Store { lanes: lanes.clone(), events: vec![ev(19, 0, 0, 127, 0), ev(19, 0, 960, 0, 0)] };
        assert_eq!(render(&r, &slur), vec![ev(19, 0, 0, 1, 0), ev(19, 0, 960, 0, 0)]);
    }

    #[test]
    fn staccato_shortened_by_the_profile() {
        // the codes' file: half, a quarter (its Shorten rules, on CC15 = 3 and 4)
        assert_eq!(shorten_factors(&own(), &own()), vec![(3, 0.5), (4, 0.25)]);
        // a user profile: its staccato shortened to 60%, its staccatissimo a keyswitch (not shortened)
        let user = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"S","version":1,"rules":{
            "staccato":{"type":"shorten","length":60},"staccatissimo":{"type":"keyswitch","note":25}}}"#).unwrap();
        assert_eq!(shorten_factors(&user, &own()), vec![(3, 0.6)]);
        // a staccato still read as CC15 = 3 by a user profile's rendering (its Shorten
        // rule keeps the lane)
        let user = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"S","version":1,"rules":{
            "staccato":{"type":"cc","cc":32,"value":1}}}"#).unwrap();
        let mut lanes = READ_CCS.to_vec();
        lanes.push(11);
        let out = render(&Rendering::Rules(Rules::of(&user, &own())), &Store { lanes, events: vec![ev(15, 0, 0, 3, 0)] });
        assert_eq!(out, vec![ev(32, 0, 0, 1, 0)]);
    }

    /// other_values: a lane's values no marking has go to the MIDI as they are, and come back
    #[test]
    fn values_no_marking_has() {
        let p = |settings: &str| crate::profiles::from_json(format!(r#"{{"format":"ScoreEditor MIDI profile","name":"P","settings":{settings},"rules":{{
            "pizzicato":{{"type":"cc","cc":18,"value":12}},"pedal":{{"type":"cc","cc":64,"value":127}},
            "staccato":{{"type":"shorten","length":50,"cc":15,"value":3}},"tremolo_2":{{"type":"repeat","rate":"16ths"}}}}}}"#).as_bytes()).unwrap();
        let st = Store { lanes: vec![11, 15, 16, 18, 19, 20, 24, 25, 64, 102, 103, 111], events: vec![
            ev(18, 0, 0, 7, 0), ev(15, 0, 0, 3, 0), ev(102, 0, 0, 2, 0), ev(18, 0, 480, 12, 0), ev(64, 0, 480, 90, 0), ev(102, 0, 480, 0, 0), ev(18, 0, 960, 0, 0)] };
        let r = Rendering::Rules(Rules::of(&p(r#"{"other_values":true}"#), &own()));
        let mut want: Vec<Event> = st.events.iter().filter(|e| e.cc != 102).cloned().collect();
        want.sort_by_key(|e| (e.ppq, e.cc));
        assert_eq!(render(&r, &st), want, "all but the tremolos' lane");
        assert_eq!(read_back(&r, &st.lanes, &ev(18, 0, 0, 7, 0)), Some(ev(18, 0, 0, 7, 0)));
        assert_eq!(read_back(&r, &st.lanes, &ev(7, 0, 0, 7, 0)), None);
        let r = Rendering::Rules(Rules::of(&p("{}"), &own()));
        assert!(!render(&r, &st).iter().any(|e| e.v == 7 || e.v == 90 || e.cc == 15), "without it: the markings' only");
        assert_eq!(read_back(&r, &st.lanes, &ev(18, 0, 0, 7, 0)), None);
    }

    /// fff held, then a diminuendo: not an fp
    #[test]
    fn a_diminuendo_from_fff_is_no_fp() {
        let p = crate::profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"P","rules":{
            "fp":{"type":"cc","cc":11,"value":96,"after":40},"dyn_source":{"type":"cc","cc":11}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&p, &own()));
        let of = |ppq: i64, v: i64| render(&r, &Store { lanes: vec![11, 15], events: vec![ev(11, 0, 0, 127, 0), ev(11, 0, 60, 127, 1), ev(11, 0, ppq, v, 0)] })
            .iter().map(|e| e.v).collect::<Vec<_>>();
        assert_eq!(of(480, 49), [96, 96, 40]);
        assert_eq!((of(480, 33), of(3840, 49)), (vec![127, 127, 33], vec![127, 127, 49]));
    }

    fn lanes() -> Vec<i64> { let mut l = READ_CCS.to_vec(); l.push(11); l }
    /// a library's articulation controller (CC32), shared: ord. 0, staccato 1, legato 2, pizz. 3, arco 4
    fn switch() -> Rendering {
        Rendering::Rules(Rules::of(&profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Switch","version":1,"rules":{
            "ord":{"type":"cc","cc":32,"value":0},"staccato":{"type":"cc","cc":32,"value":1},"slur":{"type":"cc","cc":32,"value":2},
            "pizzicato":{"type":"cc","cc":32,"value":3},"arco":{"type":"cc","cc":32,"value":4}}}"#).unwrap(), &own()))
    }
    fn placed(r: &Rendering, notes: i64, end: i64, entering: Vec<Event>) -> Rendering { r.placed(Place { tail: Some(Tail { notes, end }), entering }) }

    /// two lanes' markings on one controller: each place a marking begins or ends, what those in force give it
    #[test]
    fn markings_sharing_a_controller() {
        let r = Rendering::Rules(Rules::of(&profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Legato","version":1,"rules":{
            "slur":{"type":"cc","cc":58,"value":1},"staccato":{"type":"cc","cc":58,"value":2}}}"#).unwrap(), &own()));
        // (a slur over four quarters, a staccato on the 2nd: legato, staccato, legato again, then 0)
        let st = Store { lanes: lanes(), events: vec![ev(19, 0, 0, 1, 0), ev(15, 0, 959, 3, 0), ev(15, 0, 1919, 0, 0), ev(19, 0, 3839, 0, 0)] };
        assert_eq!(render(&r, &st), vec![ev(58, 0, 0, 1, 0), ev(58, 0, 959, 2, 0), ev(58, 0, 1919, 1, 0), ev(58, 0, 3839, 0, 0)]);
        // (the slur's own value back where the staccato ends: not the staccato's own, read back)
        let tagged = render_tagged(&r, &st);
        assert!(tagged[2].reset && !tagged[1].reset, "{tagged:?}");
        // (a slur beginning under a staccato: staccato still; legato after it)
        let st = Store { lanes: lanes(), events: vec![ev(15, 0, 0, 3, 0), ev(19, 0, 0, 1, 0), ev(15, 0, 959, 0, 0), ev(19, 0, 1919, 0, 0)] };
        assert_eq!(render(&r, &st), vec![ev(58, 0, 0, 2, 0), ev(58, 0, 959, 1, 0), ev(58, 0, 1919, 0, 0)]);
        // (arco, its lane's rest, under the slur: the slur's; and the staccato's own first, over both)
        let r = switch();
        let st = Store { lanes: lanes(), events: vec![ev(18, 0, 0, 12, 0), ev(18, 0, 959, 0, 0), ev(19, 0, 1919, 1, 0), ev(15, 0, 2879, 3, 0),
                                                       ev(15, 0, 3839, 0, 0), ev(19, 0, 4799, 0, 0)] };
        assert_eq!(render(&r, &st), vec![ev(32, 0, 0, 3, 0), ev(32, 0, 959, 4, 0), ev(32, 0, 1919, 2, 0), ev(32, 0, 2879, 1, 0),
                                         ev(32, 0, 3839, 2, 0), ev(32, 0, 4799, 4, 0)]);
        // (a drawn 0 on it says nothing of which lane rests: the MIDI's own)
        assert_eq!(read_back(&r, &st.lanes, &ev(32, 0, 0, 0, 0)), None);
    }

    /// a note's markings still on where the clip's notes end end there, as the score starts each clip with them at rest
    #[test]
    fn a_note_marking_ends_with_the_clip_s_notes() {
        let r = Rendering::Rules(Rules::of(&user(), &own()));
        // (staccato from the 3rd quarter on, voice 2's too, its notes ending at 3840, the clip at 7680)
        let st = Store { lanes: lanes(), events: vec![ev(15, 0, 1919, 3, 0), ev(15, 1, 1919, 3, 0)] };
        assert_eq!(render(&r, &st), vec![ev(32, 0, 1919, 1, 0), ev(32, 1, 1919, 1, 0)], "not told where it ends: left as it is");
        let out = render_tagged(&placed(&r, 3840, 7680, Vec::new()), &st);
        assert_eq!(out.iter().map(|t| t.e.clone()).collect::<Vec<_>>(), vec![ev(32, 0, 1919, 1, 0), ev(32, 1, 1919, 1, 0), ev(32, 0, 3840, 0, 0), ev(32, 1, 3840, 0, 0)]);
        assert!(out[2].reset && out[2].origin == 0 && out[3].origin == 1, "from the event that left it on: {out:?}");
        // (at rest already: nothing more; set after the last note: ended after it, inside the clip)
        let rested = Store { lanes: lanes(), events: vec![ev(15, 0, 1919, 3, 0), ev(15, 0, 2879, 0, 0)] };
        assert_eq!(render(&placed(&r, 3840, 7680, Vec::new()), &rested), render(&r, &rested));
        let late = Store { lanes: lanes(), events: vec![ev(15, 0, 5000, 3, 0)] };
        assert_eq!(render(&placed(&r, 3840, 7680, Vec::new()), &late), vec![ev(32, 0, 5000, 1, 0), ev(32, 0, 5001, 0, 0)]);
        let last = Store { lanes: lanes(), events: vec![ev(15, 0, 7679, 3, 0)] };
        assert_eq!(render(&placed(&r, 3840, 7680, Vec::new()), &last), vec![ev(32, 0, 7679, 1, 0), ev(32, 0, 7679, 0, 0)]);
        // (outside the clip: not played, nothing to end)
        let out_of = Store { lanes: lanes(), events: vec![ev(15, 0, 7680, 3, 0)] };
        assert_eq!(render(&placed(&r, 3840, 7680, Vec::new()), &out_of), vec![ev(32, 0, 7680, 1, 0)]);
        // (what carries on, a slur, a pizz., doesn't end there)
        let on = Store { lanes: lanes(), events: vec![ev(18, 0, 0, 12, 0), ev(19, 0, 0, 1, 0)] };
        assert_eq!(render(&placed(&r, 3840, 7680, Vec::new()), &on), render(&r, &on));
        // (a profile of the lanes' own, the tremolos' switch as it is: their own 0s)
        let p = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Lanes","version":1,"settings":{"other_values":true,"tremolo_switch":true},
            "rules":{"staccato":{"cc":15,"length":50,"type":"shorten","value":3},"tenuto":{"cc":24,"type":"cc","value":1}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&p, &own()));
        let st = Store { lanes: lanes(), events: vec![ev(15, 0, 959, 3, 0), ev(24, 0, 959, 1, 0), ev(102, 0, 959, 2, 0)] };
        let mut got = render(&placed(&r, 1920, 3840, Vec::new()), &st);
        got.sort_by_key(|e| (e.ppq, e.cc));
        assert_eq!(got, vec![ev(15, 0, 959, 3, 0), ev(24, 0, 959, 1, 0), ev(102, 0, 959, 2, 0), ev(15, 0, 1920, 0, 0), ev(24, 0, 1920, 0, 0), ev(102, 0, 1920, 0, 0)]);
    }

    /// what the clips before leave on: in force from the clip's start, where a controller goes back to
    #[test]
    fn markings_the_clips_before_leave_on() {
        let r = switch();
        assert!(r.needs_entering() && !Rendering::Rules(Rules::of(&user(), &own())).needs_entering(), "only a profile it changes");
        // (pizz. from the clip before: a staccato note, then back to pizz., not ord.; and where the notes end)
        let st = Store { lanes: lanes(), events: vec![ev(15, 0, 959, 3, 0), ev(15, 0, 1919, 0, 0), ev(15, 0, 2879, 3, 0)] };
        let r = placed(&r, 3840, 7680, vec![ev(18, 0, 0, 12, 0)]);
        assert_eq!(render(&r, &st), vec![ev(32, 0, 959, 1, 0), ev(32, 0, 1919, 3, 0), ev(32, 0, 2879, 1, 0), ev(32, 0, 3840, 3, 0)]);
        // (none: ord.'s)
        let r = placed(&switch(), 3840, 7680, Vec::new());
        assert_eq!(render(&r, &st), vec![ev(32, 0, 959, 1, 0), ev(32, 0, 1919, 0, 0), ev(32, 0, 2879, 1, 0), ev(32, 0, 3840, 0, 0)]);
        // (the clip's own technique over it)
        let own_arco = Store { lanes: lanes(), events: vec![ev(18, 0, 0, 0, 0), ev(15, 0, 959, 3, 0), ev(15, 0, 1919, 0, 0)] };
        let r = placed(&switch(), 3840, 7680, vec![ev(18, 0, 0, 12, 0)]);
        assert_eq!(render(&r, &own_arco), vec![ev(32, 0, 0, 4, 0), ev(32, 0, 959, 1, 0), ev(32, 0, 1919, 4, 0)]);

        // keyswitches: a pizz. left on is the first note's, not ord.; arco under a slur, the slur's
        let ks = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"K","version":1,"rules":{
            "ord":{"type":"keyswitch","note":23},"slur":{"type":"keyswitch","note":26},"pizzicato":{"type":"keyswitch","note":28},
            "arco":{"type":"keyswitch","note":29}}}"#).unwrap();
        let r = Rendering::Rules(Rules::of(&ks, &own()));
        assert!(r.needs_entering());
        let none = Store { lanes: lanes(), events: Vec::new() };
        let at = |r: &Rendering, st: &Store, notes: &[(i64, i64)]| keyswitches(r, st, notes).iter().map(|n| (n.ppq, n.ks.pitch)).collect::<Vec<_>>();
        assert_eq!(at(&r, &none, &[(0, 0), (960, 0)]), vec![(0, 23)]);
        assert_eq!(at(&r.placed(Place { tail: None, entering: vec![ev(18, 0, 0, 12, 0)] }), &none, &[(0, 0), (960, 0)]), vec![(0, 28)]);
        let slurred = Store { lanes: lanes(), events: vec![ev(18, 0, 0, 0, 0), ev(19, 0, 959, 1, 0), ev(19, 0, 1919, 0, 0)] };
        assert_eq!(at(&r, &slurred, &[(0, 0), (960, 0), (1920, 0)]), vec![(0, 29), (959, 26), (1919, 29)]);
    }

    /// Pull: a value changed by hand on a shared controller to another lane's marking: this one's not there
    #[test]
    fn a_shared_controller_changed_by_hand() {
        let r = Rendering::Rules(Rules::of(&profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"Legato","version":1,"rules":{
            "slur":{"type":"cc","cc":58,"value":1},"staccato":{"type":"cc","cc":58,"value":2}}}"#).unwrap(), &own()));
        let st = Store { lanes: lanes(), events: vec![ev(19, 0, 0, 1, 0), ev(15, 0, 959, 3, 0), ev(15, 0, 1919, 0, 0), ev(19, 0, 3839, 0, 0)] };
        let gen = render(&r, &st);
        // (the staccato's 2 made the slur's 1: no staccato there, the slur in force already)
        let midi: Vec<Event> = gen.iter().map(|e| if e.ppq == 959 { ev(58, 0, 959, 1, 0) } else { e.clone() }).collect();
        let (got, changed) = pull(&r, &st, &gen, &midi);
        assert!(changed);
        assert_eq!(got.events, vec![ev(19, 0, 0, 1, 0), ev(15, 0, 959, 0, 0), ev(15, 0, 1919, 0, 0), ev(19, 0, 3839, 0, 0)]);
        // (with no slur: the slur in force from there)
        let st = Store { lanes: lanes(), events: vec![ev(15, 0, 959, 3, 0), ev(15, 0, 1919, 0, 0)] };
        let gen = render(&r, &st);
        let midi: Vec<Event> = gen.iter().map(|e| if e.ppq == 959 { ev(58, 0, 959, 1, 0) } else { e.clone() }).collect();
        let (got, _) = pull(&r, &st, &gen, &midi);
        assert!(got.events.contains(&ev(15, 0, 959, 0, 0)) && got.events.iter().any(|e| e.cc == 19 && e.ppq == 959 && e.v != 0), "{:?}", got.events);
    }
}
