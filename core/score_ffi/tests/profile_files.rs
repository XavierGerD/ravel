//! MIDI profiles as files (profile_files.rs, profiles.rs, midi_rules.rs), what the core's own tests leave: a new
//! profile's file, every marking None; the editor's Sample, read-only, its rules; Sample duplicated into a profile of
//! the user's; a file named apart from its profile saved and deleted as that file; the editor's own not deleted;
//! fp's and a tremolo's rules typed. (Names refused, the list's order, Rename and Delete: profile_files.rs's tests;
//! notes and the other rules typed: midi_rules.rs's; the profiles' menu and MIDI Setup: setup.rs.)
use crate::common;
use common::*;
use score_core::{midi_rules, profile_files as pf, profiles};

fn user(name: &str) -> String { folder(name).join("ScoreEditor/MIDI Profiles").to_string_lossy().into_owned() }
fn file(path: &str) -> Value { serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap() }
fn rule(p: &profiles::Profile, id: &str) -> Value {
    let r = p.rules.iter().find(|r| r.0 == id).unwrap_or_else(|| panic!("no rule {id}")).1.clone();
    plain(&r)
}
/// a profile's value as JSON
fn plain(v: &profiles::Value) -> Value {
    use profiles::Value as P;
    match v {
        P::Int(i) => json!(i),
        P::Float(f) => json!(f),
        P::Bool(b) => json!(b),
        P::Str(s) => json!(String::from_utf8_lossy(s)),
        P::Array(a) => Value::Array(a.iter().map(plain).collect()),
        P::Object(m) => Value::Object(m.iter().map(|(k, v)| (String::from_utf8_lossy(k).into_owned(), plain(v))).collect()),
    }
}
fn files(dir: &str) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    l.sort();
    l
}

#[test]
fn a_new_profile_and_the_editors_own() {
    let _one = alone();
    let user = user("profile-files");
    let (p, f) = pf::create("", &user, b"  Spitfire Strings ").unwrap();
    let saved = file(&f);
    assert_eq!((String::from_utf8_lossy(&p.name).into_owned(), f.ends_with("/Spitfire Strings.json")), ("Spitfire Strings".into(), true), "named as typed, trimmed");
    assert_eq!((saved["format"].clone(), saved["version"].clone(), saved["name"].clone()), (json!("ScoreEditor MIDI profile"), json!(1), json!("Spitfire Strings")), "saved as JSON");
    let rules = saved["rules"].as_object().unwrap();
    assert!(rules.len() == profiles::MARKINGS.len() && rules.values().all(|r| *r == json!({ "type": "none" })), "a rule for every marking, each None");

    let l = pf::list("", &user);
    let sample = l.iter().find(|x| x.profile.name == b"Sample").expect("the editor's Sample");
    assert!(sample.factory && sample.file.ends_with("tests/profiles/Sample.json") && l[0].profile.name == b"Sample", "the editor's own, first, read-only");
    assert_eq!(rule(&sample.profile, "staccato"), json!({ "type": "shorten", "length": 50, "cc": 15, "value": 3 }));
    assert_eq!((rule(&sample.profile, "pizzicato"), rule(&sample.profile, "mf"), rule(&sample.profile, "tremolo_2")),
               (json!({ "type": "cc", "cc": 18, "value": 12 }), json!({ "type": "cc", "cc": 11, "value": 80 }), json!({ "type": "repeat", "rate": "16ths" })), "the CCs the editor writes");
    let none: Vec<&str> = profiles::MARKINGS.iter().copied().filter(|&m| m != "ord" && rule(&sample.profile, m)["type"] == "none").collect();
    assert!(none.is_empty(), "every marking but ord. plays on Sample: {none:?}");

    let v = pf::value(&sample.profile);
    let (_, mine) = pf::duplicate("", &user, b"NP Mine", v.get("rules").unwrap(), v.get("settings")).unwrap();
    let copy = pf::list("", &user).into_iter().find(|x| x.profile.name == b"NP Mine").unwrap();
    assert!(!copy.factory && copy.file == mine && rule(&copy.profile, "staccato") == rule(&sample.profile, "staccato") && file(&mine)["rules"]["mf"] == json!({ "type": "cc", "cc": 11, "value": 80 }),
            "Sample duplicated: its rules in a profile of the user's");
    assert!(pf::delete(&user, b"Sample", Some(&sample.file), true).is_err() && std::path::Path::new(&sample.file).is_file(), "the editor's own can't be deleted");
}

#[test]
fn a_file_named_apart_from_its_profile() {
    let _one = alone();
    let user = user("profile-hand");
    std::fs::create_dir_all(&user).unwrap();
    let hand = format!("{user}/hand.json");
    std::fs::write(&hand, json!({ "format": "ScoreEditor MIDI profile", "version": 1, "name": "By Hand", "rules": {} }).to_string()).unwrap();
    let p = pf::list("", &user).into_iter().find(|x| x.profile.name == b"By Hand").unwrap();
    assert_eq!(p.file, hand);
    let mut v = pf::value(&p.profile);
    let profiles::Value::Object(m) = &mut v else { panic!() };
    let Some(profiles::Value::Object(rules)) = m.get_mut(&b"rules"[..]) else { panic!() };
    rules.insert(b"slur".to_vec(), profiles::Value::Object([(b"type".to_vec(), profiles::Value::Str(b"cc".to_vec())), (b"cc".to_vec(), profiles::Value::Int(68)), (b"value".to_vec(), profiles::Value::Int(127))].into()));
    assert_eq!(pf::save(&user, &v, Some(&p.file)).unwrap(), hand);
    assert_eq!((files(&user), file(&hand)["rules"]["slur"]["cc"].clone()), (vec!["hand.json".to_string()], json!(68)), "saved in that file, no second one");
    pf::delete(&user, b"By Hand", Some(&p.file), false).unwrap();
    assert!(files(&user).is_empty(), "...and deleted as that file");
}

#[test]
fn rules_typed() {
    let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(midi_rules::rule_from("fp", "cc", &t(&["11", "96", "49"]), 11), Ok(json!({ "type": "cc", "cc": 11, "value": 96, "after": 49 })), "fp's CC: its value, then the one after");
    assert_eq!(midi_rules::rule_from("tremolo_2", "repeat", &t(&["unmeasured"]), 11), Ok(json!({ "type": "repeat", "rate": "unmeasured" })), "a tremolo's rate one of its rates");
}
