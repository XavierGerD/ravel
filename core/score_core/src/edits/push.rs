//! Push to MIDI and Pull from MIDI (edit.lua's E.push_to_midi, E.pull_from_midi: docs/HOSTS.md,
//! phase 4, group 6): a take's MIDI and its written layer settled, one way or the other. This is
//! their notes' part; the markings' part (lanes.rs's settle) comes first (take_acts.rs).

use super::*;

/// whether the take has its written layer yet (LY.initialized)
fn initialized(h: &dyn Host, clip: Clip) -> bool { h.clip_get(clip, notes::LAYER_KEY).is_some_and(|t| !t.is_empty()) }

/// each note's record (LY.match), for the take's notes as they are
fn matched(h: &dyn Host, clip: Clip, notes: &[notes::Note], recs: &[Rec]) -> Vec<Option<usize>> {
    let rk: Vec<(f64, i64)> = recs.iter().map(|r| (r.s, r.p)).collect();
    let ns: Vec<(f64, i64)> = notes.iter().map(|n| (n.s, layer::kp(n.pitch as i64, n.chan as i64))).collect();
    layer::match_records(&rk, &ns, notes::tolerance(h, clip))
}

/// edit.lua's record_of_playing: a note written as it plays (a staccato note's played length read
/// back through its voice's length lane; the written map keeps it while it plays shorter)
fn record_of_playing(h: &dyn Host, env: &mut dyn Env, clip: Clip, n: &notes::Note, wmap: &mut HashMap<String, (f64, f64)>) -> Rec {
    let key = note_key(n.s, n.pitch as i64, n.chan as i64);
    let plays = n.e - n.s;
    let vel = Some(n.vel as f64);
    if let Some(&(w, p)) = wmap.get(&key) {
        if (plays - p).abs() < 1.0 { return Rec { s: n.s, p: n.pitch as i64, len: w, vel, cuts: None } }
    }
    let factor = length_factor(h, env, clip, n.s, layer::second(n.chan as i64));
    let len = (plays / factor.unwrap_or(1.0) + 0.5).floor();
    if factor.is_some() && len > plays { wmap.insert(key, (len, plays)); } else { wmap.remove(&key); }
    // (the record's pitch the MIDI's, as the Lua's: not its voice's key, LY.kp)
    Rec { s: n.s, p: n.pitch as i64, len, vel, cuts: None }
}

/// E.pull_from_midi's notes: each take's layer made what its MIDI plays (the exact start, length,
/// velocity; only_selected: the selected notes, the others keeping their records)
pub fn pull(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], only_selected: bool) -> Result<Out, String> {
    for &clip in takes {
        let mut wmap = staccato_map(h, clip);
        let notes = env.stage(clip).notes.clone();
        let (recs, matches) = if initialized(h, clip) {
            let recs = notes::read_layer(h, clip).unwrap_or_default();
            let m = matched(h, clip, &notes, &recs);
            (recs, m)
        } else {
            (Vec::new(), vec![None; notes.len()])
        };
        let mut out = Vec::new();
        for (k, n) in notes.iter().enumerate() {
            if n.muted { continue }
            match matches[k] {
                Some(ri) if only_selected && !n.sel => {
                    let rec = &recs[ri];
                    out.push(Rec { s: rec.s, p: n.pitch as i64, len: rec.len, vel: rec.vel, cuts: None });
                }
                _ => out.push(record_of_playing(h, env, clip, n, &mut wmap)),
            }
        }
        if !notes::write_layer(h, clip, &out) { return Err("edits: a written layer it can't write".into()) }
        written_save(h, env, clip, &WMap { map: wmap, lay: None })?;
    }
    Ok(Out::default())
}

/// E.push_to_midi's notes: each written note of the takes' MIDI back at its start and length (a
/// staccato note its share, a slur's last note joined to the next as it was), its velocity,
/// unmuted (only_selected: the selected notes). How many notes changed (the cut count).
pub fn push(h: &dyn Host, env: &mut dyn Env, takes: &[Clip], only_selected: bool) -> Result<Out, String> {
    let mut changed = 0;
    for &clip in takes {
        if !initialized(h, clip) { continue }
        let mut map = staccato_map(h, clip);
        let notes = env.stage(clip).notes.clone();
        let recs = notes::read_layer(h, clip).unwrap_or_default();
        let matches = matched(h, clip, &notes, &recs);
        for (k, n) in notes.iter().enumerate() {
            let Some(ri) = matches[k] else { continue };
            if only_selected && !n.sel { continue }
            let rec = &recs[ri];
            let factor = length_factor(h, env, clip, rec.s, layer::second(n.chan as i64));
            let mut played = (rec.len * factor.unwrap_or(1.0) + 0.5).floor().max(1.0);
            if factor.is_none() {                         // (a slur's last note joined to the next slur)
                if let Some(&(w, p)) = map.get(&note_key(n.s, n.pitch as i64, n.chan as i64)) {
                    if p > w && (w - rec.len).abs() < 1.0 { played = p }
                }
            }
            let vel = rec.vel.map(|v| v as i32);
            if n.s != rec.s || n.e != rec.s + played || n.muted || vel.is_some_and(|v| v != n.vel) {
                env.stage(clip).set(k, None, Some(false), Some(rec.s), Some(rec.s + played), None, None, vel, true);
                changed += 1;
            }
            let key = note_key(rec.s, n.pitch as i64, n.chan as i64);
            if played != rec.len { map.insert(key, (rec.len, played)); } else { map.remove(&key); }
        }
        env.sort(clip);
        written_save(h, env, clip, &WMap { map, lay: None })?;
    }
    Ok(Out { cut: changed, ..Out::default() })
}
