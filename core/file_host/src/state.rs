//! The project whole, as text (JSON): what a MIDI file can't hold is in it, and the rest too, so it's
//! enough by itself (a plugin's state). Beside a MIDI file it is the sidecar, `<the file>.rv`, with
//! the hash of the MIDI file written with it: the MIDI changed since by something else, its notes and
//! tempo are the file's, and what was kept is given back to the tracks by their names (`merge`).
//!
//! { ravel: 1, midi: hash, project: { section: { key: value } }, extra: [[tick, hex]], tempo: [[seconds,
//! bpm, num, den, gradual, flags]], master: track, tracks: [{ guid, name, values, store: { key: value },
//! send: guid, items: [{ guid, pos, len, offs, mute, loop, store, midi: hex (as MIDI_GetAllEvts), tension:
//! [[cc, value]] }] }] }. A value: its text as it is, or { hex } when it isn't UTF-8.

use std::rc::Rc;

use serde_json::{json, Map as Object, Value};

use crate::smf::Event;
use crate::song::{Item, Midi, Song, Store, Track, LIVE};
use crate::tempo::{Map, Marker};
use crate::{Ids, Project};

fn hex(b: &[u8]) -> String { b.iter().map(|b| format!("{b:02x}")).collect() }
fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() { return None }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}
fn put(b: &[u8]) -> Value { std::str::from_utf8(b).map_or_else(|_| json!({ "hex": hex(b) }), |s| json!(s)) }
fn get(v: &Value) -> Option<Vec<u8>> { v.as_str().map(|s| s.as_bytes().to_vec()).or_else(|| unhex(v["hex"].as_str()?)) }
fn put_store(s: &Store) -> Value { Value::Object(s.iter().map(|(k, v)| (k.clone(), put(v))).collect()) }
fn get_store(v: &Value) -> Store { v.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), get(v)?))).collect() }

/// a hash of a file's bytes, to know it by
pub fn hash(b: &[u8]) -> String {
    let mut h = [0xcbf2_9ce4_8422_2325u64, 0x6c62_272e_07bb_0142];
    for &b in b { for (k, h) in h.iter_mut().enumerate() { *h = (*h ^ (b as u64 + k as u64 * 0x9E37)).wrapping_mul(0x100_0000_01b3) } }
    format!("{}-{:016x}{:016x}", b.len(), h[0], h[1])
}

fn put_track(s: &Song, t: &Track) -> Value {
    let values: Object<String, Value> = t.values.iter().filter(|(k, _)| !LIVE.contains(&k.as_str())).map(|(k, v)| (k.clone(), json!(v))).collect();
    let items: Vec<Value> = t.items.iter().map(|i| {
        let tension: Vec<Value> = i.midi.ccs.iter().enumerate().filter(|(_, c)| c.tension != 0.0).map(|(k, c)| json!([k, c.tension])).collect();
        json!({ "guid": i.guid, "pos": i.pos, "len": i.len, "offs": i.offs, "mute": i.mute, "loop": i.loop_src, "store": put_store(&i.store),
                "midi": hex(&i.midi.raw(s.end_tick(i))), "tension": tension })
    }).collect();
    json!({ "guid": t.guid, "name": put(&t.name), "values": values, "store": put_store(&t.store), "items": items,
            "send": t.send.and_then(|id| s.track(id)).map(|t| t.guid.clone()) })
}

pub fn write(s: &Song, p: &Project, extra: &[Event], midi: &str) -> String {
    let mut project: Object<String, Value> = Object::new();
    for ((sec, k), v) in p { project.entry(sec.clone()).or_insert_with(|| json!({}))[k] = put(v) }
    let tempo: Vec<Value> = s.map.markers.iter().map(|m| json!([m.time, m.bpm, m.num, m.den, m.lin, m.flag])).collect();
    let extra: Vec<Value> = extra.iter().map(|e| json!([e.tick, hex(&e.msg)])).collect();
    let tracks: Vec<Value> = s.tracks.iter().map(|t| put_track(s, t)).collect();
    let v = json!({ "ravel": 1, "midi": midi, "project": project, "extra": extra, "tempo": tempo, "master": put_track(s, &s.master), "tracks": tracks });
    serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
}

fn get_track(v: &Value, ids: &mut Ids) -> Option<Track> {
    let num = |v: &Value| v.as_f64().filter(|n| n.is_finite());
    let guid = |v: &Value, ids: &mut Ids| v.as_str().filter(|g| !g.is_empty()).map_or_else(|| ids.guid(), String::from);
    let mut items = Vec::new();
    for i in v["items"].as_array().into_iter().flatten() {
        let mut m = Midi::from_raw(&unhex(i["midi"].as_str()?)?)?;
        for t in i["tension"].as_array().into_iter().flatten() {
            if let (Some(k), Some(x)) = (t[0].as_u64(), num(&t[1])) { if let Some(c) = m.ccs.get_mut(k as usize) { c.tension = x } }
        }
        items.push(Item { id: ids.next(), pos: num(&i["pos"])?, len: num(&i["len"])?, offs: num(&i["offs"])?, mute: i["mute"] == true,
                          loop_src: num(&i["loop"]).unwrap_or(0.0), clip: ids.next(), guid: guid(&i["guid"], ids), store: get_store(&i["store"]), midi: Rc::new(m) });
    }
    let values = v["values"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), num(v)?))).collect();
    Some(Track { id: ids.next(), guid: guid(&v["guid"], ids), name: get(&v["name"])?, values, store: get_store(&v["store"]), items, send: None })
}

pub struct Read { pub song: Song, pub project: Project, pub extra: Vec<Event>, pub midi: String }

pub fn read(text: &str, ids: &mut Ids) -> Result<Read, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    match v["ravel"].as_i64() {
        Some(1) => {}
        Some(_) => return Err("it was written by a newer Ravel".into()),
        None => return Err("it isn't Ravel's".into()),
    }
    let bad = || "part of it can't be read".to_string();
    let list = |k: &str| v[k].as_array().cloned().ok_or_else(bad);
    let markers = list("tempo")?.iter().map(|m| {
        let n = |k: usize| m[k].as_f64();
        Some(Marker { time: n(0)?, bpm: n(1).filter(|b| *b > 0.0)?, num: n(2)? as i32, den: n(3)? as i32, lin: m[4] == true, flag: m[5].as_i64().map(|f| f as i32) })
    }).collect::<Option<Vec<_>>>().ok_or_else(bad)?;
    let extra = list("extra")?.iter().map(|e| Some(Event { tick: e[0].as_i64()?, msg: unhex(e[1].as_str()?).filter(|m| m.len() >= 2)? })).collect::<Option<Vec<_>>>().ok_or_else(bad)?;
    let mut tracks = list("tracks")?.iter().map(|t| get_track(t, ids)).collect::<Option<Vec<_>>>().ok_or_else(bad)?;
    let by: Vec<(String, usize)> = tracks.iter().map(|t| (t.guid.clone(), t.id)).collect();
    for (t, v) in tracks.iter_mut().zip(list("tracks")?) {
        t.send = v["send"].as_str().and_then(|g| by.iter().find(|b| b.0 == g)).map(|b| b.1);
    }
    let master = get_track(&v["master"], ids).ok_or_else(bad)?;
    let mut project = Project::new();
    for (sec, o) in v["project"].as_object().into_iter().flatten() { for (k, v) in get_store(o) { project.insert((sec.clone(), k), v); } }
    Ok(Read { song: Song { tracks, master, map: Rc::new(Map::new(markers)) }, project, extra, midi: v["midi"].as_str().unwrap_or("").into() })
}

/// A MIDI file changed since `old` was kept with it: its music (`new`), each track with what the old one
/// of its name was kept with (the next of that name, for several); with none of its name but as many
/// tracks as there were, the one in its place. The folders stay around what's in them.
pub fn merge(old: Song, new: Song) -> Song {
    let olds: Vec<usize> = (0..old.tracks.len()).filter(|&i| !old.tracks[i].items.is_empty()).collect();
    let mut of: Vec<Option<usize>> = vec![None; new.tracks.len()];
    for (k, t) in new.tracks.iter().enumerate() {
        of[k] = olds.iter().copied().find(|&i| old.tracks[i].name == t.name && !of.contains(&Some(i)));
    }
    if olds.len() == new.tracks.len() {
        for k in 0..of.len() { if of[k].is_none() && !of.contains(&Some(olds[k])) { of[k] = Some(olds[k]) } }
    }
    let map = new.map;
    let mut fresh: Vec<Option<Track>> = new.tracks.into_iter().map(Some).collect();
    let mut out: Vec<Track> = Vec::new();
    for (i, mut t) in old.tracks.into_iter().enumerate() {
        if t.items.is_empty() { out.push(t); continue }
        let Some(k) = of.iter().position(|o| *o == Some(i)) else {
            // (gone: the folders it closed end before it)
            let depth = t.value("I_FOLDERDEPTH");
            if let Some(last) = out.last_mut().filter(|_| depth < 0.0) { let d = last.value("I_FOLDERDEPTH"); last.values.insert("I_FOLDERDEPTH".into(), d + depth); }
            continue
        };
        let n = fresh[k].take().expect("each taken once");
        let mut items = n.items;
        if let ([was], [now]) = (&mut t.items[..], &mut items[..]) {
            if was.pos == 0.0 && was.offs == 0.0 { now.store = std::mem::take(&mut was.store); now.guid = std::mem::take(&mut was.guid) }
        }
        out.push(Track { name: n.name, items, ..t });
    }
    out.extend(fresh.into_iter().flatten());
    Song { tracks: out, master: old.master, map }
}
