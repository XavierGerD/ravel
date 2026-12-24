//! Instruments that sound late played earlier: a profile can say how late each sounds (its `settings`'
//! `late`: a plugin's name, one of its parameters, the seconds for each value of it), and the tracks
//! played through that plugin (or a keyboard's hand whose other hand has it) are given REAPER's track
//! media playback offset, so they sound with the rest of the score. Only a track whose offset is off, or
//! set by this (P_EXT ScoreEditor.late_offset), is touched. The writes are given back, and the frame makes
//! them (frame.rs's play_on_time).

use score_host::{Host, Track};

use crate::layer::{lua_tostring, Num};
use crate::profiles::{Profile, Value};

const OFFSET_KEY: &str = "ScoreEditor.late_offset";

/// how late a profile's instruments sound
#[derive(Clone, Debug, PartialEq)]
pub struct Late {
    /// a part of the plugin's identifier
    plugin: String,
    /// its parameter that says which instrument it is, from 0
    param: i32,
    /// that parameter's values, and the seconds each is late
    seconds: Vec<(i64, f64)>,
}

impl Late {
    /// a profile's `late` setting (None: it has none, or one that can't be read)
    pub fn of(p: &Profile) -> Option<Late> {
        let v = p.setting("late")?;
        let (Some(Value::Str(plugin)), Some(Value::Object(list))) = (v.get("plugin"), v.get("seconds")) else { return None };
        if plugin.is_empty() { return None }
        let seconds = list.iter().filter_map(|(k, v)| {
            let s = match v { Value::Int(i) => *i as f64, Value::Float(f) => *f, _ => return None };
            Some((std::str::from_utf8(k).ok()?.trim().parse().ok()?, s))
        }).collect();
        Some(Late { plugin: String::from_utf8_lossy(plugin).into_owned(), param: v.get("param").and_then(Value::int).unwrap_or(0) as i32, seconds })
    }
    /// the plugin's place among a track's effects
    fn on(&self, h: &dyn Host, t: Track) -> Option<i32> { h.track_fx(t)?.iter().position(|id| id.contains(&self.plugin)).map(|i| i as i32) }
    /// the seconds for a value of the parameter (rounded)
    fn at(&self, v: f64) -> f64 {
        let k = (v + 0.5).floor();
        self.seconds.iter().find(|e| e.0 as f64 == k).map_or(0.0, |e| e.1)
    }
}

/// a write to a track: a number (REAPER: SetMediaTrackInfo_Value) or the offset's own record
#[derive(Clone, Debug)]
pub enum Write {
    /// (track, "D_PLAY_OFFSET" or "I_PLAY_OFFSET_FLAG", value)
    Value(Track, &'static str, f64),
    /// (track, P_EXT ScoreEditor.late_offset's new text)
    Offset(Track, Vec<u8>),
}

/// a track to play on time: it, the others it may take the plugin from (a keyboard's other hands), how late its
/// profile says its instruments are
pub struct Part { pub track: Track, pub hands: Vec<Track>, pub late: Option<Late> }

/// the writes that put each track on time, in order; one whose profile says nothing: the offset this set
/// taken away again
pub fn align(h: &dyn Host, parts: &[Part]) -> Result<Vec<Write>, String> {
    let mut out = Vec::new();
    for p in parts {
        let tr = p.track;
        let mut want = 0.0;
        if let Some(l) = &p.late {
            let src = l.on(h, tr).map(|fx| (tr, fx)).or_else(|| p.hands.iter().find_map(|&o| l.on(h, o).map(|fx| (o, fx))));
            if let Some((s, fx)) = src { want = -l.at(h.track_fx_param(s, fx, l.param).ok_or("late: no parameter")?) }
        }
        let mine = h.track_get_bytes(tr, OFFSET_KEY).unwrap_or_default();
        let flag = (h.track_value(tr, "I_PLAY_OFFSET_FLAG").ok_or("late: no offset flag")? + 0.5).floor();
        let cur = h.track_value(tr, "D_PLAY_OFFSET").ok_or("late: no offset")?;
        // (the user's own offset: left alone, unless it's what this would set: then it's this one's, as a
        // project from before the profiles had it)
        if mine.is_empty() && (flag as i64) & 1 != 1 && cur.abs() >= 1e-9 && (want == 0.0 || (cur - want).abs() > 1e-6) { continue }
        if want != 0.0 {
            if flag != 0.0 || (cur - want).abs() > 1e-6 {
                out.push(Write::Value(tr, "D_PLAY_OFFSET", want));
                out.push(Write::Value(tr, "I_PLAY_OFFSET_FLAG", 0.0));     // (on, in seconds)
            }
            let text = lua_tostring(Num::F(want)).into_bytes();
            if mine != text { out.push(Write::Offset(tr, text)) }
        } else if !mine.is_empty() {
            out.push(Write::Value(tr, "D_PLAY_OFFSET", 0.0));
            out.push(Write::Value(tr, "I_PLAY_OFFSET_FLAG", 1.0));
            out.push(Write::Offset(tr, Vec::new()));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profiles_delays_read() {
        let p = |settings: &str| crate::profiles::from_json(format!(r#"{{"format":"ScoreEditor MIDI profile","name":"P","rules":{{}},"settings":{settings}}}"#).as_bytes()).unwrap();
        let l = Late::of(&p(r#"{"late":{"plugin":"My Player","param":2,"seconds":{"0":0.012,"65":0.028,"x":1}}}"#)).unwrap();
        assert_eq!((l.plugin.as_str(), l.param, l.at(0.2), l.at(64.9), l.at(3.0)), ("My Player", 2, 0.012, 0.028, 0.0));
        assert!(Late::of(&p("{}")).is_none() && Late::of(&p(r#"{"late":{"plugin":"","seconds":{}}}"#)).is_none());
    }
}
