//! What a profile's settings ask of a plugin on its instrument's track (profiles/SETTINGS.md), so that an
//! instrument library that is told things by a plugin of its own (NotePerformer, by NotePerformer Control) plays
//! through an ordinary profile as it did when the editor knew it by name:
//! - `dynamics_from`: the dynamics' controller chosen by one of the plugin's parameters (NotePerformer Control's
//!   Dynamics source: CC11, CC1, CC2, or the notes' velocities), track by track;
//! - `given_to`: the instruments the profile is given the first time the editor sees them, when they keep none:
//!   those with the plugin on a track, and with `before_profiles`, those whose MIDI the editor wrote before there
//!   were profiles (once np_tracks.rs's seed_profiles).
//!
//! (`late`, how late the instruments sound, is late.rs's; `tremolo_switch` link.rs's and fingered.rs's.)

use score_host::{Host, Track};

use crate::profiles::{Profile, Value};

/// a plugin's place among a track's effects: the first whose identifier (or name, where it has none) has `plugin` in it
pub fn plugin_on(h: &dyn Host, t: Track, plugin: &str) -> Option<i32> {
    if plugin.is_empty() { return None }
    h.track_fx(t)?.iter().position(|id| id.contains(plugin)).map(|i| i as i32)
}

fn text(v: Option<&Value>) -> Option<String> {
    match v { Some(Value::Str(s)) if !s.is_empty() => Some(String::from_utf8_lossy(s).into_owned()), _ => None }
}

/// where an instrument's dynamics go
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DynTo { Cc(i64), Velocity }

/// a profile's `dynamics_from`: `{ "plugin": "NotePerformer Control", "param": 2, "to": { "0": 11, "1": 1, "2": 2,
/// "3": "velocity" } }`
#[derive(Clone, Debug, PartialEq)]
pub struct DynamicsFrom {
    /// a part of the plugin's identifier
    pub plugin: String,
    /// its parameter that says where the dynamics go, from 0
    pub param: i32,
    /// that parameter's values, and where each sends them
    to: Vec<(i64, DynTo)>,
}

impl DynamicsFrom {
    /// a profile's (None: it has none, or one that can't be read)
    pub fn of(p: &Profile) -> Option<DynamicsFrom> {
        let v = p.setting("dynamics_from")?;
        let plugin = text(v.get("plugin"))?;
        let Some(Value::Object(list)) = v.get("to") else { return None };
        let to = list.iter().filter_map(|(k, v)| {
            let k = std::str::from_utf8(k).ok()?.trim().parse().ok()?;
            let to = if v.str_is("velocity") { DynTo::Velocity } else { DynTo::Cc(v.int().filter(|c| (0..128).contains(c))?) };
            Some((k, to))
        }).collect();
        Some(DynamicsFrom { plugin, param: v.get("param").and_then(Value::int).unwrap_or(0) as i32, to })
    }
    /// where a track's dynamics go, by the plugin's parameter there (rounded); None: the plugin isn't there, or
    /// its value isn't listed (the profile's own rules, then)
    pub fn on(&self, h: &dyn Host, t: Track) -> Option<DynTo> {
        let fx = plugin_on(h, t, &self.plugin)?;
        let k = (h.track_fx_param(t, fx, self.param)? + 0.5).floor() as i64;
        self.to.iter().find(|e| e.0 == k).map(|e| e.1)
    }
}

/// the rules of the dynamics: those on the profile's dynamics controller move with it
const DYNAMICS: [&str; 12] = ["dyn_source", "ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "fp", "sfz", "hairpin"];

fn is_cc(r: &Value) -> bool { r.get("type").is_some_and(|t| t.str_is("cc") || t.str_is("cc_velocity")) }

/// the profile as a track plays it whose plugin sends its dynamics elsewhere: the dynamics' rules on the
/// profile's dynamics controller (its Dynamics from's; sfz's only when it's on that one too) moved to `to`'s; or,
/// to the notes' velocities, Dynamics from by velocity and none of them on a controller
pub fn with_dynamics(p: &Profile, to: DynTo) -> Profile {
    let mut q = p.clone();
    let source = p.rules.iter().find(|r| r.0 == "dyn_source").map(|r| &r.1).filter(|r| is_cc(r)).and_then(|r| r.get("cc")?.int());
    let Some(from) = source else {
        // (no controller of its own: Dynamics from alone, moved)
        if let Some(r) = q.rules.iter_mut().find(|r| r.0 == "dyn_source") { r.1 = dyn_rule(to) }
        return q;
    };
    for (id, r) in q.rules.iter_mut() {
        if !DYNAMICS.contains(id) || !is_cc(r) || r.get("cc").and_then(Value::int) != Some(from) { continue }
        match (to, *id) {
            (DynTo::Velocity, "dyn_source") => *r = dyn_rule(to),
            (DynTo::Velocity, _) => *r = Value::Object([(b"type".to_vec(), Value::Str(b"none".to_vec()))].into_iter().collect()),
            (DynTo::Cc(c), _) => if let Value::Object(m) = r { m.insert(b"cc".to_vec(), Value::Int(c)); },
        }
    }
    q
}
fn dyn_rule(to: DynTo) -> Value {
    let mut m = std::collections::BTreeMap::new();
    match to {
        DynTo::Cc(c) => { m.insert(b"type".to_vec(), Value::Str(b"cc".to_vec())); m.insert(b"cc".to_vec(), Value::Int(c)); }
        DynTo::Velocity => { m.insert(b"type".to_vec(), Value::Str(b"velocity".to_vec())); }
    }
    Value::Object(m)
}

/// the profile a track plays by: as its file says, or with its dynamics where its plugin sends them
pub fn as_played<'a>(h: &dyn Host, t: Track, p: &'a Profile) -> std::borrow::Cow<'a, Profile> {
    match DynamicsFrom::of(p).and_then(|d| d.on(h, t)) {
        Some(to) => std::borrow::Cow::Owned(with_dynamics(p, to)),
        None => std::borrow::Cow::Borrowed(p),
    }
}

/// what a track's reading depends on of the plugins its profiles watch: each `dynamics_from`'s parameter, where
/// the track has its plugin (collect.rs puts them in the track's key)
pub fn watched(h: &dyn Host, t: Track, list: &[DynamicsFrom]) -> Vec<Option<u64>> {
    list.iter().map(|d| plugin_on(h, t, &d.plugin).and_then(|fx| h.track_fx_param(t, fx, d.param)).map(f64::to_bits)).collect()
}

/// a profile's `given_to`: `{ "plugin": "NotePerformer", "before_profiles": true }`
#[derive(Clone, Debug, PartialEq)]
pub struct GivenTo {
    /// a part of the identifier of a plugin on one of the instrument's tracks
    pub plugin: Option<String>,
    /// an instrument whose MIDI the editor wrote before profiles too
    pub before_profiles: bool,
}

impl GivenTo {
    pub fn of(p: &Profile) -> Option<GivenTo> {
        let v = p.setting("given_to")?;
        let g = GivenTo { plugin: text(v.get("plugin")), before_profiles: matches!(v.get("before_profiles"), Some(Value::Bool(true))) };
        (g.plugin.is_some() || g.before_profiles).then_some(g)
    }
    /// whether a track is one of those the profile is given to
    fn takes(&self, h: &dyn Host, t: Track) -> bool {
        self.plugin.as_deref().is_some_and(|p| plugin_on(h, t, p).is_some()) || (self.before_profiles && written_before_profiles(h, t))
    }
}

/// Whether a track's MIDI says the editor wrote its markings before there were profiles (all of them in the lanes'
/// own encoding, then, which was NotePerformer's): one of its takes keeps notation lanes, or has an unmuted controller
/// message on a lane only that encoding uses (the markings' lanes, but the sustain pedal's). (Once lanes.rs's
/// played_by_noteperformer.)
pub fn written_before_profiles(h: &dyn Host, track: Track) -> bool {
    let only_lanes = |cc: i32| cc as i64 != crate::codes::CC_PEDAL && crate::link::READ_CCS.contains(&(cc as i64));
    h.track_clips(track).into_iter().any(|clip| {
        h.clip_get(clip, crate::lanes::KEY).is_some() || h.ccs(clip).iter().any(|c| !c.muted && c.chanmsg == 0xB0 && only_lanes(c.msg2))
    })
}

/// the writes that give an instrument (a keyboard's hands together, `group`) its profile the first time the editor
/// sees it: the first of `profiles` whose `given_to` takes one of its tracks, when none of them keeps a profile; and
/// every track of it marked seen. (track, key without the "ScoreEditor." prefix, value); made as the editor's own
/// bookkeeping (no undo step)
pub fn seeds(h: &dyn Host, profiles: &[(Vec<u8>, GivenTo)], group: &[Track]) -> Vec<(Track, &'static str, Vec<u8>)> {
    let ext = |t: Track, k: &str| h.track_get_bytes(t, &format!("ScoreEditor.{k}")).filter(|v| !v.is_empty());
    if group.iter().all(|&t| ext(t, "midi_profile_seen").is_some()) { return Vec::new() }
    let kept = group.iter().any(|&t| ext(t, "midi_profile").is_some());
    let given = if kept { None } else { profiles.iter().find(|(_, g)| group.iter().any(|&t| g.takes(h, t))).map(|e| &e.0) };
    let mut out = Vec::new();
    for &t in group {
        if let Some(name) = given { out.push((t, "midi_profile", name.clone())) }
        out.push((t, "midi_profile_seen", b"1".to_vec()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    fn profile(settings: &str) -> Profile {
        crate::profiles::from_json(format!(r#"{{"format":"ScoreEditor MIDI profile","name":"P","settings":{settings},"rules":{{
            "dyn_source":{{"type":"cc","cc":11}},"p":{{"type":"cc","cc":11,"value":49}},"f":{{"type":"cc","cc":11,"value":96}},
            "fp":{{"type":"cc","cc":11,"value":127,"after":49}},"sfz":{{"type":"cc","cc":25,"value":8}},"hairpin":{{"type":"cc","cc":11,"ramp":true}},
            "staccato":{{"type":"cc","cc":15,"value":3}}}}}}"#).as_bytes()).unwrap()
    }
    fn rule<'a>(p: &'a Profile, id: &str) -> &'a Value { &p.rules.iter().find(|r| r.0 == id).unwrap().1 }
    fn cc_of(p: &Profile, id: &str) -> Option<i64> { rule(p, id).get("cc").and_then(Value::int) }

    /// a track with effects (identifiers), each's parameters, its data and its clips' data
    #[derive(Default)]
    struct Fake { fx: Vec<String>, params: HashMap<(i32, i32), f64>, ext: RefCell<HashMap<String, Vec<u8>>> }
    impl Host for Fake {
        fn clip_get(&self, _: score_host::Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: score_host::Clip, _: &str, _: &str) -> bool { true }
        fn midi_hash(&self, _: score_host::Clip) -> Option<String> { None }
        fn ccs(&self, _: score_host::Clip) -> Vec<score_host::Cc> { Vec::new() }
        fn cc_insert(&self, _: score_host::Clip, _: &score_host::Cc) -> bool { true }
        fn cc_delete(&self, _: score_host::Clip, _: i32) -> bool { true }
        fn cc_set_shape(&self, _: score_host::Clip, _: i32, _: i32, _: f64) -> bool { true }
        fn cc_sort(&self, _: score_host::Clip) {}
        fn track_fx(&self, _: Track) -> Option<Vec<String>> { Some(self.fx.clone()) }
        fn track_fx_param(&self, _: Track, fx: i32, param: i32) -> Option<f64> { self.params.get(&(fx, param)).copied() }
        fn track_get(&self, _: Track, key: &str) -> Option<String> { self.ext.borrow().get(key).map(|v| String::from_utf8_lossy(v).into_owned()) }
    }
    const NP: &str = r#"{"dynamics_from":{"plugin":"NotePerformer Control","param":2,"to":{"0":11,"1":1,"2":2,"3":"velocity","x":4}}}"#;

    #[test]
    fn the_dynamics_where_the_plugin_sends_them() {
        let p = profile(NP);
        let d = DynamicsFrom::of(&p).unwrap();
        assert_eq!((d.plugin.as_str(), d.param, d.to.len()), ("NotePerformer Control", 2, 4));
        let t = Track(std::ptr::null_mut());
        let h = |v: f64| Fake { fx: vec!["VST: ReaEQ".into(), "JS: NotePerformer Control.jsfx".into()], params: HashMap::from([((1, 2), v)]), ..Default::default() };
        assert_eq!((d.on(&h(0.0), t), d.on(&h(1.0), t), d.on(&h(2.2), t), d.on(&h(3.0), t)), (Some(DynTo::Cc(11)), Some(DynTo::Cc(1)), Some(DynTo::Cc(2)), Some(DynTo::Velocity)));
        assert_eq!(d.on(&Fake::default(), t), None, "no plugin there: the profile as it is");
        assert!(matches!(as_played(&Fake::default(), t, &p), std::borrow::Cow::Borrowed(_)));
        // (CC1: every rule of the dynamics on CC1; sfz, an accent's CC25, stays)
        let q = as_played(&h(1.0), t, &p);
        assert_eq!(["dyn_source", "p", "f", "fp", "hairpin", "sfz", "staccato"].map(|id| cc_of(&q, id)), [Some(1), Some(1), Some(1), Some(1), Some(1), Some(25), Some(15)]);
        assert_eq!(rule(&q, "fp").get("after").and_then(Value::int), Some(49));
        // (velocity: Dynamics from by velocity, none on a controller)
        let q = with_dynamics(&p, DynTo::Velocity);
        assert!(rule(&q, "dyn_source").get("type").unwrap().str_is("velocity"));
        assert!(["p", "f", "fp", "hairpin"].iter().all(|id| rule(&q, id).get("type").unwrap().str_is("none")));
        assert_eq!(cc_of(&q, "sfz"), Some(25));
        assert!(DynamicsFrom::of(&profile("{}")).is_none() && DynamicsFrom::of(&profile(r#"{"dynamics_from":{"plugin":"","to":{}}}"#)).is_none());
    }

    #[test]
    fn a_profile_given_the_first_time() {
        let t = Track(std::ptr::null_mut());
        let g = GivenTo::of(&profile(r#"{"given_to":{"plugin":"NotePerformer"}}"#)).unwrap();
        assert_eq!(g, GivenTo { plugin: Some("NotePerformer".into()), before_profiles: false });
        assert!(GivenTo::of(&profile(r#"{"given_to":{}}"#)).is_none());
        let list = vec![(b"NotePerformer".to_vec(), g)];
        let np = Fake { fx: vec!["VST: NotePerformerBridge (Wallander)".into()], ..Default::default() };
        assert_eq!(seeds(&np, &list, &[t]), vec![(t, "midi_profile", b"NotePerformer".to_vec()), (t, "midi_profile_seen", b"1".to_vec())]);
        // (another library's: seen, given none)
        let other = Fake { fx: vec!["VSTi: Kontakt".into()], ..Default::default() };
        assert_eq!(seeds(&other, &list, &[t]), vec![(t, "midi_profile_seen", b"1".to_vec())]);
        // (one that keeps a profile: seen; one seen already: nothing)
        np.ext.borrow_mut().insert("ScoreEditor.midi_profile".into(), b"Strings".to_vec());
        assert_eq!(seeds(&np, &list, &[t]), vec![(t, "midi_profile_seen", b"1".to_vec())]);
        np.ext.borrow_mut().insert("ScoreEditor.midi_profile".into(), Vec::new());
        np.ext.borrow_mut().insert("ScoreEditor.midi_profile_seen".into(), b"1".to_vec());
        assert!(seeds(&np, &list, &[t]).is_empty());
    }
}
