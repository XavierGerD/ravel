//! MIDI profiles' files (score/profiles.lua's P.list, P.exists, P.save, P.create, P.duplicate,
//! P.rename, P.delete, ported): the editor's own folder (read-only) and
//! the user's, each profile a `.json` file named after it. The same files, names, order and
//! messages as the Lua's, so MIDI Setup reads the same either way (tests/test_profiles_core.py
//! compares them). Plain files: no DAW in it; the folders are the caller's (the user's is in
//! REAPER's resource folder).
//!
//! Names are compared as the Lua's `string.lower` does in the C locale: ASCII letters only.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::io;

use crate::profiles::{self, Profile, Value};

/// a profile read from a folder: its file, and whether it is one of the editor's own
#[derive(Clone, Debug, PartialEq)]
pub struct Listed { pub profile: Profile, pub file: String, pub factory: bool }

/// a name as the Lua's `string.lower` has it
pub fn lower(s: &[u8]) -> Vec<u8> { s.to_ascii_lowercase() }

/// what an I/O error says, as Lua's io.open and os.remove word it: "path: " and C's strerror
fn why(path: &str, e: &io::Error) -> String { format!("{path}: {}", strerror(e)) }
/// an I/O error as C's strerror words it
fn strerror(e: &io::Error) -> String {
    let text = e.to_string();
    match text.rfind(" (os error ") { Some(i) if text.ends_with(')') => text[..i].to_string(), _ => text }
}

/// a profile's file in the user's folder: its name without the characters file systems refuse
/// (P.file_of)
pub fn file_of(user: &str, name: &[u8]) -> String {
    let clean: Vec<u8> = name.iter().map(|&c| if br#"\/:*?"<>|"#.contains(&c) { b'_' } else { c }).collect();
    format!("{user}/{}.json", String::from_utf8_lossy(&clean))
}

/// the folder of read-only profiles to use: the one given, else (the tests') RAVEL_OWN_PROFILES
fn own_dir(dir: &str) -> String {
    if dir.is_empty() { std::env::var("RAVEL_OWN_PROFILES").unwrap_or_default() } else { dir.into() }
}

/// the profiles in a folder (its .json files that are profiles; "": none), by name (case aside;
/// one name twice: by file)
fn read_dir(dir: &str, factory: bool) -> Vec<Listed> {
    let mut out = Vec::new();
    if dir.is_empty() { return out }
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.to_ascii_lowercase().ends_with(".json") { continue }
        let file = format!("{dir}/{name}");
        if !std::fs::metadata(&file).is_ok_and(|m| m.is_file()) { continue }
        let Ok(text) = std::fs::read(&file) else { continue };
        let Ok(profile) = profiles::from_json(&text) else { continue };
        out.push(Listed { profile, file, factory });
    }
    out.sort_by(|a, b| lower(&a.profile.name).cmp(&lower(&b.profile.name)).then_with(|| a.file.cmp(&b.file)));
    out
}

/// every profile (P.list): the editor's own first, then the user's (one named as one before it
/// left out)
pub fn list(factory: &str, user: &str) -> Vec<Listed> {
    let mut out = read_dir(&own_dir(factory), true);
    for p in read_dir(user, false) {
        let key = lower(&p.profile.name);
        if !out.iter().any(|o| lower(&o.profile.name) == key) { out.push(p) }
    }
    out
}

/// whether a name is taken (P.exists): "None", a profile's, a file's; `but`: the file of the
/// profile being renamed, not counted
pub fn exists(factory: &str, user: &str, name: &[u8], but: Option<&str>) -> bool {
    if lower(name) == lower(b"None") { return true }
    let own = but.map(|f| f.to_ascii_lowercase());
    let path = file_of(user, name);
    if own.as_deref() != Some(path.to_ascii_lowercase().as_str()) && std::fs::File::open(&path).is_ok() { return true }
    let key = lower(name);
    list(factory, user).iter().any(|p| lower(&p.profile.name) == key && own.as_deref() != Some(p.file.to_ascii_lowercase().as_str()))
}

/// a name typed for a profile: trimmed (C's white space), else why not (new_name)
fn new_name(factory: &str, user: &str, name: &[u8], but: Option<&str>) -> Result<Vec<u8>, String> {
    let ws = |c: &u8| matches!(c, b' ' | 9..=13);
    let start = name.iter().position(|c| !ws(c)).unwrap_or(name.len());
    let end = name.iter().rposition(|c| !ws(c)).map_or(start, |i| i + 1);
    let name = &name[start..end];
    if name.is_empty() { return Err("Give the profile a name.".into()) }
    if exists(factory, user, name, but) {
        return Err(format!("There is already a profile named \"{}\".", String::from_utf8_lossy(name)))
    }
    Ok(name.to_vec())
}

/// a profile as P.to_json takes it: { name, rules }
pub fn value(p: &Profile) -> Value {
    let rules = p.rules.iter().map(|(id, r)| (id.as_bytes().to_vec(), r.clone())).collect();
    let mut v = BTreeMap::from([(b"name".to_vec(), Value::Str(p.name.clone())), (b"rules".to_vec(), Value::Object(rules))]);
    if let Some(s) = &p.settings { v.insert(b"settings".to_vec(), s.clone()); }
    Value::Object(v)
}

/// a profile ({ name, rules }) written to its file (P.save): `file`, else one named after it in the
/// user's folder (made first). The file written, else why not (as Lua's io.open words it).
pub fn save(user: &str, profile: &Value, file: Option<&str>) -> Result<String, String> {
    let _ = std::fs::create_dir_all(user);
    let path = match file {
        Some(f) => f.to_string(),
        None => match profile.get("name") { Some(Value::Str(n)) => file_of(user, n), _ => return Err("the profile has no name".into()) },
    };
    std::fs::write(&path, profiles::to_json(profile)).map_err(|e| why(&path, &e))?;
    Ok(path)
}

/// a new profile from scratch, saved (P.create): it and its file, else why not
pub fn create(factory: &str, user: &str, name: &[u8]) -> Result<(Profile, String), String> {
    let name = new_name(factory, user, name, None)?;
    let p = profiles::blank(&name);
    let file = save(user, &value(&p), None).map_err(|e| format!("The profile could not be saved: {e}"))?;
    Ok((p, file))
}

/// a copy of a profile's rules under a new name, the user's, saved (P.duplicate): it and its
/// file, else why not
pub fn duplicate(factory: &str, user: &str, name: &[u8], rules: &Value, settings: Option<&Value>) -> Result<(Profile, String), String> {
    let name = new_name(factory, user, name, None)?;
    let mut v = BTreeMap::from([(b"name".to_vec(), Value::Str(name)), (b"rules".to_vec(), rules.clone())]);
    if let Some(s) = settings { v.insert(b"settings".to_vec(), s.clone()); }
    let v = Value::Object(v);
    let p = profiles::from_json(&profiles::to_json(&v)).map_err(|e| String::from_utf8_lossy(&e).into_owned())?;   // (a copy, as written)
    let file = save(user, &value(&p), None).map_err(|e| format!("The profile could not be saved: {e}"))?;
    Ok((p, file))
}

/// a profile renamed, its file with it (P.rename): its new name and file, else why not (the
/// editor's own can't be)
pub fn rename(factory: &str, user: &str, profile: &Value, file: Option<&str>, is_factory: bool, to: &[u8]) -> Result<(Vec<u8>, String), String> {
    if is_factory { return Err("The editor's own profiles can't be renamed.".into()) }
    let Some(Value::Str(old_name)) = profile.get("name") else { return Err("the profile has no name".into()) };
    let old_file = file.map_or_else(|| file_of(user, old_name), str::to_string);
    let name = new_name(factory, user, to, Some(&old_file))?;
    let path = file_of(user, &name);
    if path != old_file {
        // (a change of case only, too; Lua 5.4's os.rename words its error without the file)
        std::fs::rename(&old_file, &path).map_err(|e| format!("The profile could not be renamed: {}", strerror(&e)))?;
    }
    let mut renamed = profile.clone();
    if let Value::Object(m) = &mut renamed { m.insert(b"name".to_vec(), Value::Str(name.clone())); }
    if let Err(e) = save(user, &renamed, Some(&path)) {
        let _ = std::fs::rename(&path, &old_file);
        return Err(format!("The profile could not be saved: {e}"))
    }
    Ok((name, path))
}

/// a profile's file deleted (P.delete), else why not (the editor's own can't be). As C's remove:
/// an empty folder too.
pub fn delete(user: &str, name: &[u8], file: Option<&str>, is_factory: bool) -> Result<(), String> {
    if is_factory { return Err("The editor's own profiles can't be deleted.".into()) }
    let path = file.map_or_else(|| file_of(user, name), str::to_string);
    let r = if std::fs::metadata(&path).is_ok_and(|m| m.is_dir()) { std::fs::remove_dir(&path) } else { std::fs::remove_file(&path) };
    r.map_err(|e| format!("The profile could not be deleted: {}", why(&path, &e)))
}

/// a folder's .json files as they are: each one's name and bytes, by name (none: no such folder)
pub fn snapshot(dir: &str) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    if dir.is_empty() { return out }
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.to_ascii_lowercase().ends_with(".json") || !e.path().is_file() { continue }
        if let Ok(bytes) = std::fs::read(e.path()) { out.push((name, bytes)) }
    }
    out.sort();
    out
}

/// a folder's .json files put back as a snapshot had them: those made since gone (none_made), the others written
/// again where they changed or went; else why not
pub fn restore(dir: &str, files: &[(String, Vec<u8>)], none_made: bool) -> Result<(), String> {
    if dir.is_empty() { return Ok(()) }
    for (name, _) in snapshot(dir) {
        if !none_made || files.iter().any(|f| f.0 == name) { continue }
        let path = format!("{dir}/{name}");
        std::fs::remove_file(&path).map_err(|e| format!("The profile could not be deleted: {}", why(&path, &e)))?;
    }
    if !files.is_empty() { let _ = std::fs::create_dir_all(dir); }
    for (name, bytes) in files {
        let path = format!("{dir}/{name}");
        if std::fs::read(&path).ok().as_ref() == Some(bytes) { continue }
        std::fs::write(&path, bytes).map_err(|e| format!("The profile could not be saved: {}", why(&path, &e)))?;
    }
    Ok(())
}

// ---- to Lua ----

fn lua_str(s: &[u8], out: &mut String) { profiles::lua(&Value::Str(s.to_vec()), out) }

/// a profile as a Lua table: { name =, rules = { [id] = rule }, file =, factory = true }
pub fn profile_lua(p: &Profile, file: &str, factory: bool, out: &mut String) {
    out.push_str("{name=");
    lua_str(&p.name, out);
    out.push_str(",rules={");
    for (i, (id, r)) in p.rules.iter().enumerate() {
        if i > 0 { out.push(',') }
        let _ = write!(out, "{id}=");
        profiles::lua(r, out);
    }
    out.push_str("},file=");
    lua_str(file.as_bytes(), out);
    if factory { out.push_str(",factory=true") }
    out.push('}');
}

/// one of the operations above, asked as JSON ({ op, factory, user, ... }), answered as a Lua chunk:
/// - list: { profile... }
/// - exists { name, but }: true or false
/// - save { profile, file }: { file = } or { error = }
/// - create { name }, duplicate { name, rules }: { profile = } or { error = }
/// - rename { profile, file, is_factory, to }: { name =, file = } or { error = }
/// - delete { name, file, is_factory }: {} or { error = }
///
/// With whether the files may have changed (any operation but list and exists).
pub fn op_lua(json: &[u8]) -> Result<(String, bool), String> {
    let v = match profiles::decode(json) { Ok(Some(v)) => v, Ok(None) => return Err("profile files: nothing asked".into()), Err(e) => return Err(format!("profile files: {}", String::from_utf8_lossy(&e))) };
    let text = |k: &str| match v.get(k) { Some(Value::Str(s)) => Some(String::from_utf8_lossy(s).into_owned()), _ => None };
    let bytes = |k: &str| match v.get(k) { Some(Value::Str(s)) => s.clone(), _ => Vec::new() };
    let flag = |k: &str| matches!(v.get(k), Some(Value::Bool(true)));
    let (factory, user) = (text("factory").unwrap_or_default(), text("user").unwrap_or_default());
    let empty = Value::Object(BTreeMap::new());
    let mut out = String::from("return ");
    let op = text("op");
    let wrote = !matches!(op.as_deref(), Some("list" | "exists"));
    let err = |e: String, out: &mut String| { out.push_str("{error="); lua_str(e.as_bytes(), out); out.push('}') };
    match op.as_deref() {
        Some("list") => {
            out.push('{');
            for (i, p) in list(&factory, &user).iter().enumerate() {
                if i > 0 { out.push(',') }
                profile_lua(&p.profile, &p.file, p.factory, &mut out);
            }
            out.push('}');
        }
        Some("exists") => out.push_str(if exists(&factory, &user, &bytes("name"), text("but").as_deref()) { "true" } else { "false" }),
        Some("save") => match save(&user, v.get("profile").unwrap_or(&empty), text("file").as_deref()) {
            Ok(f) => { out.push_str("{file="); lua_str(f.as_bytes(), &mut out); out.push('}') }
            Err(e) => err(e, &mut out),
        },
        Some(op @ ("create" | "duplicate")) => {
            let r = if op == "create" { create(&factory, &user, &bytes("name")) }
                    else { duplicate(&factory, &user, &bytes("name"), v.get("rules").unwrap_or(&empty), v.get("settings")) };
            match r {
                Ok((p, f)) => { out.push_str("{profile="); profile_lua(&p, &f, false, &mut out); out.push('}') }
                Err(e) => err(e, &mut out),
            }
        }
        Some("rename") => match rename(&factory, &user, v.get("profile").unwrap_or(&empty), text("file").as_deref(), flag("is_factory"), &bytes("to")) {
            Ok((n, f)) => { out.push_str("{name="); lua_str(&n, &mut out); out.push_str(",file="); lua_str(f.as_bytes(), &mut out); out.push('}') }
            Err(e) => err(e, &mut out),
        },
        Some("delete") => match delete(&user, &bytes("name"), text("file").as_deref(), flag("is_factory")) {
            Ok(()) => out.push_str("{}"),
            Err(e) => err(e, &mut out),
        },
        other => return Err(format!("profile files: no operation {other:?}")),
    }
    Ok((out, wrote))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> String {
        let d = std::env::temp_dir().join(format!("score_profile_files_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.to_string_lossy().into_owned()
    }
    fn names(l: &[Listed]) -> Vec<String> { l.iter().map(|p| String::from_utf8_lossy(&p.profile.name).into_owned()).collect() }

    #[test]
    fn the_files_as_the_lua_keeps_them() {
        let (factory, user) = (tmp("factory"), tmp("user"));
        std::fs::write(format!("{factory}/Shipped.json"), profiles::to_json(&value(&profiles::blank(b"Shipped")))).unwrap();
        assert_eq!(file_of(&user, b"a/b:c?"), format!("{user}/a_b_c_.json"));

        let (p, f) = create(&factory, &user, b"  strings ").unwrap();
        assert_eq!((p.name.as_slice(), f.clone()), (&b"strings"[..], format!("{user}/strings.json")));
        assert_eq!(create(&factory, &user, b"Strings").unwrap_err(), "There is already a profile named \"Strings\".");
        assert_eq!(create(&factory, &user, b"none").unwrap_err(), "There is already a profile named \"none\".");
        assert_eq!(create(&factory, &user, b" \t").unwrap_err(), "Give the profile a name.");
        assert_eq!(create(&factory, &user, b"shipped").unwrap_err(), "There is already a profile named \"shipped\".");
        let (d, _) = duplicate(&factory, &user, b"Brass", &value(&p).get("rules").unwrap().clone(), None).unwrap();
        assert_eq!(d.rules, p.rules);
        std::fs::write(format!("{user}/junk.json"), b"{").unwrap();
        std::fs::write(format!("{user}/Shipped.json"), profiles::to_json(&value(&profiles::blank(b"Shipped")))).unwrap();
        let l = list(&factory, &user);
        assert_eq!(names(&l), ["Shipped", "Brass", "strings"], "the editor's first, the user's by name, one named as the editor's left out");
        assert!(l[0].factory && !l[1].factory);

        let (n, f2) = rename(&factory, &user, &value(&p), Some(&f), false, b"Strings").unwrap();
        assert_eq!((n.as_slice(), f2.as_str()), (&b"Strings"[..], format!("{user}/Strings.json").as_str()), "a change of case only");
        assert_eq!(rename(&factory, &user, &value(&p), Some(&f2), false, b"brass").unwrap_err(), "There is already a profile named \"brass\".");
        assert_eq!(rename(&factory, &user, &value(&p), None, true, b"x").unwrap_err(), "The editor's own profiles can't be renamed.");
        assert!(exists(&factory, &user, b"strings", None) && !exists(&factory, &user, b"strings", Some(&f2)));

        delete(&user, b"Strings", Some(&f2), false).unwrap();
        let gone = delete(&user, b"Strings", Some(&f2), false).unwrap_err();
        assert_eq!(gone, format!("The profile could not be deleted: {f2}: No such file or directory"));
        assert_eq!(names(&list(&factory, &user)), ["Shipped", "Brass"]);
        let _ = std::fs::remove_dir_all(&factory);
        let _ = std::fs::remove_dir_all(&user);
    }

    /// a profile's settings stay with it: saved, read, duplicated, renamed
    #[test]
    fn settings_kept() {
        let dir = std::env::temp_dir().join(format!("ravel_settings_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let user = dir.to_string_lossy().into_owned();
        let p = profiles::from_json(br#"{"format":"ScoreEditor MIDI profile","name":"A","rules":{},"settings":{"note_timing":true,"mine":[1]}}"#).unwrap();
        assert!(p.note_timing() && p.setting("mine").is_some());
        save(&user, &value(&p), None).unwrap();
        let read = |name: &str| list("", &user).into_iter().find(|l| l.profile.name == name.as_bytes()).unwrap();
        assert_eq!(read("A").profile.settings, p.settings);
        let v = value(&read("A").profile);
        duplicate("", &user, b"B", v.get("rules").unwrap(), v.get("settings")).unwrap();
        assert_eq!(read("B").profile.settings, p.settings);
        rename("", &user, &value(&read("B").profile), Some(&read("B").file), false, b"C").unwrap();
        assert_eq!(read("C").profile.settings, p.settings);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
