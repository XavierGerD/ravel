//! MIDI profiles taken from one computer to another (docs/MIDI_PROFILES.md): one of them written to a file of its
//! own, or all the user's in one with the profile each of the project's instruments has; and such a file read in: its
//! profiles added, those here already brought up to date (every instrument on one played by it again), the
//! instruments of the same names given theirs.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::actions::text;
use crate::bar_acts::typed;
use crate::desk::Edits;
use crate::menu_acts::field;
use crate::profile_files as files;
use crate::profiles::{self, Profile, Value as V};
use crate::tracks;

/// several profiles' file's format
const MANY: &str = "ScoreEditor MIDI profiles";

fn string(s: &str) -> V { V::Str(s.as_bytes().to_vec()) }
fn name_of(p: &Profile) -> String { String::from_utf8_lossy(&p.name).into_owned() }

/// a file of several profiles, and which one each instrument has
fn write_many(list: &[&Profile], instruments: &BTreeMap<String, String>) -> Vec<u8> {
    let on = instruments.iter().map(|(k, v)| (k.as_bytes().to_vec(), string(v))).collect();
    profiles::encode(&V::Object(BTreeMap::from([(b"format".to_vec(), string(MANY)), (b"version".to_vec(), V::Int(1)),
        (b"profiles".to_vec(), V::Array(list.iter().map(|p| files::value(p)).collect())), (b"instruments".to_vec(), V::Object(on))])))
}

/// what a file has: one profile, or several and the instruments' (their names in lower case)
struct Read { list: Vec<Profile>, instruments: BTreeMap<String, String>, one: bool }
fn read(bytes: &[u8]) -> Result<Read, String> {
    let words = |e: Vec<u8>| String::from_utf8_lossy(&e).into_owned();
    let v: Value = serde_json::from_slice(bytes).map_err(|_| "it isn't a file of MIDI profiles")?;
    if v["format"] != MANY { return Ok(Read { list: vec![profiles::from_json(bytes).map_err(words)?], instruments: BTreeMap::new(), one: true }) }
    let mut list: Vec<Profile> = Vec::new();
    for p in v["profiles"].as_array().into_iter().flatten() {
        let mut p = p.clone();
        p["format"] = json!(profiles::FORMAT);
        let p = profiles::from_json(p.to_string().as_bytes()).map_err(words)?;
        if !list.iter().any(|o| o.name.eq_ignore_ascii_case(&p.name)) { list.push(p) }
    }
    if list.is_empty() { return Err("there are no profiles in it".into()) }
    let on = v["instruments"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.trim().to_lowercase(), v.as_str()?.to_string()))).collect();
    Ok(Read { list, instruments: on, one: false })
}

fn count(n: usize, what: &str) -> String { format!("{n} {what}{}", if n == 1 { "" } else { "s" }) }

impl Edits<'_> {
    /// the profile shown (all: the user's, with the project's instruments') written to a file, its path typed
    /// (dir: the folder offered; sure: over a file there)
    fn profiles_export(&mut self, op: &Value) -> Result<bool, String> {
        let all = op["all"] == true;
        let shown = self.profile_shown();
        let Some(path) = typed(op).map(|t| field(&t, 0).to_string()).or_else(|| text(op, "path").map(String::from)) else {
            let name = match (&shown, all) { (_, true) => "MIDI Profiles".into(), (Some(l), _) => crate::export::name_for(Some(&name_of(&l.profile)), ""), _ => return Ok(false) };
            let title = if all { "Export all MIDI profiles, and which one each instrument has" } else { "Export the MIDI profile" };
            return self.ask(json!({ "act": "profiles_export", "facts": { "all": all }, "title": title, "fields": [["File", format!("{}/{name}.json", text(op, "dir").unwrap_or("")), 420]] }))
        };
        if path.is_empty() { return self.problem("Give the file's name.") }
        let path = if path.to_ascii_lowercase().ends_with(".json") { path } else { format!("{path}.json") };
        if op["sure"] != true && std::path::Path::new(&path).exists() {
            self.answer.insert("confirm".into(), json!({ "act": "profiles_export", "facts": { "all": all, "path": path, "sure": true }, "yes": "Replace", "text": format!("{path} is there already. Replace it?") }));
            return Ok(false)
        }
        let (out, said) = if all {
            let list: Vec<Profile> = self.desk.profiles().all().filter(|l| !l.factory).map(|l| l.profile.clone()).collect();
            if list.is_empty() { return self.say_box("There are no MIDI profiles of your own to export.") }
            let on = self.profiles_given()?.into_iter().map(|(_, name, p)| (name, p)).filter(|x| !x.1.is_empty()).collect();
            (write_many(&list.iter().collect::<Vec<_>>(), &on), count(list.len(), "MIDI profile"))
        } else {
            let Some(l) = shown else { return Ok(false) };
            (profiles::to_json(&files::value(&l.profile)), "the MIDI profile".into())
        };
        match std::fs::write(&path, out) {
            Err(e) => self.say_box(&format!("The file could not be written: {e}")),
            Ok(()) => self.said(&format!("Exported {said}: {path}")),
        }
    }

    /// the project's instruments: each track, its name, its profile's (empty: none)
    fn profiles_given(&mut self) -> Result<Vec<(score_host::Track, String, String)>, String> {
        let h = self.desk.act().h;
        Ok(tracks::midi_tracks(h)?.into_iter().map(|(_, t, name, _)| {
            (t, String::from_utf8_lossy(&name).trim().to_string(), crate::setup_acts::kept(h, t, "midi_profile").unwrap_or_default())
        }).collect())
    }

    /// a file of one profile (the instrument's MIDI Setup is open for then) or of several read in; asked first (sure:
    /// answered) where it changes profiles there are, or instruments' other than that one's
    fn profiles_import(&mut self, op: &Value) -> Result<bool, String> {
        let path = text(op, "path").ok_or("act: no file")?;
        let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let got = match std::fs::read(path).map_err(|e| e.to_string()).and_then(|b| read(&b)) {
            Ok(g) => g,
            Err(e) => return self.say_box(&format!("{file} could not be imported: {e}.")),
        };
        let (mut new, mut other, mut kept, mut refused) = (Vec::new(), Vec::new(), 0, Vec::new());
        for p in &got.list {
            let name = name_of(p);
            match self.desk.profiles().listed(&name) {
                _ if name.trim().eq_ignore_ascii_case("none") => refused.push(name),
                Some(l) if l.factory => refused.push(name),
                Some(l) if l.profile.rules == p.rules && l.profile.settings == p.settings => kept += 1,
                Some(l) => other.push((p, l.file.clone(), name_of(&l.profile))),
                None => new.push(p),
            }
        }
        let known = |name: &str| got.list.iter().find(|p| p.name.eq_ignore_ascii_case(name.as_bytes())).map(name_of);
        let mut give: Vec<(score_host::Track, String)> = Vec::new();
        for (t, name, now) in self.profiles_given()? {
            let Some(p) = got.instruments.get(&name.to_lowercase()) else { continue };
            let Some(p) = known(p).or_else(|| self.desk.profiles().listed(p).map(|l| name_of(&l.profile))) else { continue };
            if !p.eq_ignore_ascii_case(&now) { give.push((t, p)) }
        }
        if op["sure"] != true && !(other.is_empty() && give.is_empty()) {
            let mut what = Vec::new();
            if !other.is_empty() { what.push(format!("changes {} there already ({}), which can't be undone", count(other.len(), "profile"), other.iter().map(|o| o.2.clone()).collect::<Vec<_>>().join(", "))) }
            if !give.is_empty() { what.push(format!("gives {} in this project the profile they have in the file", count(give.len(), "instrument"))) }
            self.answer.insert("confirm".into(), json!({ "act": "profiles_import", "facts": { "path": path, "sure": true }, "yes": "Import", "text": format!("Import {file}? It {}.", what.join(", and ")) }));
            return Ok(false)
        }
        // (a new one whose file's name another has: a number after it)
        let (_, user) = self.desk.profile_dirs();
        let mut failed = None;
        for (p, at) in new.iter().map(|p| (*p, None)).chain(other.iter().map(|o| (o.0, Some(o.1.clone())))) {
            let at = at.unwrap_or_else(|| {
                let first = files::file_of(&user, &p.name);
                (1..).map(|n| if n == 1 { first.clone() } else { format!("{} {n}.json", first.trim_end_matches(".json")) }).find(|f| !std::path::Path::new(f).exists()).unwrap_or(first)
            });
            if let Err(e) = files::save(&user, &files::value(p), Some(&at)) { failed.get_or_insert(e); }
        }
        self.desk.profiles_changed();
        if let Some(e) = failed { return self.say_box(&format!("A profile could not be saved: {e}")) }
        let mut said = vec![format!("Imported {file}: {} added, {} updated", count(new.len(), "profile"), other.len())];
        if kept > 0 { said.push(format!("{kept} the same already")) }
        if !give.is_empty() { said.push(format!("{} given theirs", count(give.len(), "instrument"))) }
        if !refused.is_empty() { said.push(format!("left out: {} (a built-in name)", refused.join(", "))) }
        self.said(&(said.join("; ") + "."))?;
        // (one profile: the instrument's shown, as a new one is)
        if got.one && refused.is_empty() {
            if let Some(t) = self.midi_track() { give.extend(self.instrument(t).into_iter().map(|t| (t, name_of(&got.list[0])))) }
        }
        let mut on: Vec<score_host::Track> = Vec::new();
        for o in &other { on.extend(self.on_profile(&o.2)) }
        for (t, p) in &give {
            self.keep(&[*t], "midi_profile", p.as_bytes());
            on.push(*t);
        }
        if on.is_empty() { return Ok(false) }
        on.sort_by_key(|t| t.0 as usize);
        on.dedup();
        self.desk.act().ed.midi_setup_top();
        self.render_tracks(&on)?;
        Ok(true)
    }
    fn said(&mut self, what: &str) -> Result<bool, String> { let a = self.desk.act(); a.ed.notice(what, 6.0, a.h.now()); Ok(false) }

    /// these acts by their names (None: another's)
    pub(crate) fn share_act(&mut self, act: &str, op: &Value) -> Option<Result<bool, String>> {
        match act { "profiles_export" => Some(self.profiles_export(op)), "profiles_import" => Some(self.profiles_import(op)), _ => None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_written_and_read() {
        let (a, mut b) = (profiles::blank(b"Strings"), profiles::blank("H\u{f6}rner \"x\"".as_bytes()));
        b.rules[0].1 = profiles::decode(br#"{"type":"cc","cc":1}"#).unwrap().unwrap();
        let text = write_many(&[&a, &b], &[("Violin I".to_string(), "Strings".to_string())].into());
        let got = read(&text).unwrap();
        assert_eq!((got.list, got.one), (vec![a.clone(), b], false));
        assert_eq!(got.instruments.get("violin i").map(String::as_str), Some("Strings"));
        // (one alone; what isn't one)
        assert!(read(&profiles::to_json(&files::value(&a))).unwrap().one);
        for bad in ["", "{}", "[1]", r#"{"format":"ScoreEditor MIDI profiles"}"#] { assert!(read(bad.as_bytes()).is_err(), "{bad}") }
    }
}
