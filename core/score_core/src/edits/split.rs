//! An instrument split into tracks by articulation (docs/ROADMAP.md 45): its slurred notes on a legato
//! track, its staccato ones on another..., each to be given a sound of its own. The instrument's track
//! keeps the ordinary notes and its instrument; the new tracks come right below it, are named after it
//! ("Violin staccato") and are the same items with the other notes taken out: their markings, dynamics and
//! clefs with them. Until they have an instrument each sends its MIDI to the instrument's track, and not to
//! the master, so that it still plays as before.

use super::cc::lane_cc;
use super::*;
use crate::collect::{TAKE_DATA, TRACK_DATA};
use crate::theory::TPQ;
use crate::{lanes, codes, writes};

const EXT: &str = "ScoreEditor.";
/// what a track keeps that its new tracks aren't given: a brace with other instruments, what's moved by
/// hand for its own markings; the lyrics go with their notes
const OWN: [&str; 5] = ["group", "marks_dy", "marks_dy_upper", "marks_dy_lower", "lyrics"];
/// the tracks made, in the order they come in; a technique's come before them, by its CC value
const KINDS: [&str; 7] = ["staccato", "staccatissimo", "tremolo", "legato", "marcato", "accent", "tenuto"];

/// what a note is played with: its track's name after the instrument's ("": an ordinary note), by the lanes
/// there (CC18, 15, 102, 19, 25, 24). One on two of them: the first
fn kind(tech: i32, len: i32, trem: i32, slur: i32, acc: i32, ten: i32) -> &'static str {
    if tech != 0 { if let Some(t) = codes::technique_text(18, 0, tech as i64, false) { return t.trim_end_matches('.') } }
    match (len, acc) {
        (3, _) => "staccato",
        (4, _) => "staccatissimo",
        _ if trem != 0 => "tremolo",
        _ if slur != 0 => "legato",
        (_, 9) => "marcato",
        (_, 8) => "accent",
        _ if ten != 0 => "tenuto",
        _ => "",
    }
}

/// a take's notes' kinds, by "ppq:pitch" (channel 2's pitches from 128: layer::kp). None: a note every track
/// keeps (a keyswitch the editor wrote). A grace note is of the note after it
fn kinds(h: &dyn Host, env: &mut dyn Env, clip: Clip) -> HashMap<String, Option<&'static str>> {
    let notes = env.stage(clip).notes.clone();
    let switches = crate::keyswitch::written(h, clip);
    let graces: HashSet<i64> = take::graces(&get(h, clip, GRACE_KEY)).iter().map(|g| round(g.0.0.f())).collect();
    let mut of = |v2: bool| [18, codes::CC_LENGTH, codes::CC_TREMOLO, codes::CC_LEGATO, codes::CC_ACCENT, codes::CC_TENUTO].map(|c| lane_cc(h, env, clip, c as i32, v2));
    let lanes = [of(false), of(true)];
    let at = |s: f64, chan: i32| { let v = lanes[layer::second(chan as i64) as usize].each_ref().map(|l| lane_value(l, s + 2.0)); kind(v[0], v[1], v[2], v[3], v[4], v[5]) };
    notes.iter().map(|n| {
        let own = switches.contains(&format!("{}:{}", round(n.s), n.pitch));
        let s = if !graces.contains(&round(n.s)) { n.s } else {
            notes.iter().filter(|m| m.chan == n.chan && m.s > n.s && !graces.contains(&round(m.s))).map(|m| m.s).min_by(f64::total_cmp).unwrap_or(n.s)
        };
        (note_key(n.s, n.pitch as i64, n.chan as i64), (!own).then(|| at(s, n.chan)))
    }).collect()
}

/// a take's notes of one kind kept, the others taken out, their custom markings with them
fn keep(h: &dyn Host, env: &mut dyn Env, clip: Clip, of: &HashMap<String, Option<&'static str>>, kind: &str) -> Result<(), String> {
    let st = env.stage(clip);
    let mine = |n: &notes::Note| of.get(&note_key(n.s, n.pitch as i64, n.chan as i64)).copied().flatten().is_none_or(|k| k == kind);
    for i in (0..st.notes.len()).rev() { if !mine(&st.notes[i]) { st.delete(i); } }
    let left: HashSet<i64> = st.notes.iter().map(|n| round(n.s)).collect();
    env.sort(clip);
    let marks = take::custom_marks(&get(h, clip, MARKS_KEY));
    if !marks.is_empty() {
        let kept: Vec<_> = marks.into_iter().filter(|m| left.contains(&round(m.ppq.f()))).collect();
        h.clip_set(clip, MARKS_KEY, &String::from_utf8_lossy(&take::custom_marks_text(&kept)?));
    }
    Ok(())
}

/// The instrument's track split: how many tracks were made (the cut count; 0: its notes are all of one kind,
/// nothing is changed). lanes_on: whether the notation lanes are on
pub fn split(h: &dyn Host, env: &mut dyn Env, track: Track, lanes_on: bool) -> Result<Out, String> {
    const NO_TRACKS: &str = "edits: no tracks";
    let lanes_kept = lanes_on.then(tracks::lane_text);
    let items: Vec<_> = h.items(track).ok_or("edits: no items")?.into_iter().filter_map(|it| it.take.filter(|t| t.1).map(|t| (it, t.0))).collect();
    let mut of = Vec::new();
    // (the kinds there, and where each has a note, in ticks of the project: its lyrics go there)
    let mut found: HashMap<&'static str, HashSet<i64>> = HashMap::new();
    for (_, take) in &items {
        env.give(*take, lanes_kept.clone());
        let k = kinds(h, env, *take);
        for n in &env.stage(*take).notes {
            let Some(Some(kind)) = k.get(&note_key(n.s, n.pitch as i64, n.chan as i64)) else { continue };
            let q = h.clip_qn(*take, n.s).ok_or("edits: no time map")?;
            found.entry(kind).or_default().insert((q * TPQ as f64 + 0.5).floor() as i64);
        }
        of.push(k);
    }
    if found.len() < 2 { return Ok(Out::default()) }
    let mut made: Vec<&'static str> = found.keys().copied().filter(|k| !k.is_empty()).collect();
    made.sort_by_key(|k| (KINDS.iter().position(|x| x == k).map_or(0, |p| p + 1), *k));

    let idx = (h.track_value(track, "IP_TRACKNUMBER").ok_or(NO_TRACKS)? + 0.5).floor() as i32 - 1;
    let depth = h.track_value(track, "I_FOLDERDEPTH").ok_or(NO_TRACKS)?;
    let name = h.track_name_bytes(track).ok_or(NO_TRACKS)?;
    let lyrics = crate::track::lyrics(h, track);
    // (each take's MIDI read whole and its lanes' store, before anything is taken out)
    let mut whole = Vec::new();
    for (_, take) in &items {
        env.lanes_commit(*take);
        whole.push(h.midi_raw(*take).ok_or("edits: no MIDI")?);
    }
    for (i, kind) in made.iter().enumerate() {
        let new = h.track_insert(idx + 1 + i as i32).ok_or("edits: no track made")?;
        h.track_name_set(new, &[&name[..], if name.is_empty() { b"" } else { b" " }, kind.as_bytes()].concat());
        for k in TRACK_DATA.iter().filter(|k| !OWN.contains(k)) {
            let key = format!("{EXT}{k}");
            if let Some(v) = h.track_get_bytes(track, &key).filter(|v| !v.is_empty()) { h.track_set_bytes(new, &key, &v); }
        }
        for ((it, take), (raw, of)) in items.iter().zip(whole.iter().zip(&of)) {
            let (copy, ctake) = h.midi_item_new(new, it.pos, it.pos + it.len).ok_or("edits: no item made")?;
            h.item_set(copy, "B_LOOPSRC", it.loop_src);
            h.set_midi_raw(ctake, raw);
            for key in TAKE_DATA.iter().map(|k| format!("{EXT}{k}")).chain([lanes::HASH_KEY.to_string(), humanize::KEY.to_string()]) {
                let v = get(h, *take, &key);
                if !v.is_empty() { h.clip_set(ctake, &key, &String::from_utf8_lossy(&v)); }
            }
            env.give(ctake, lanes_kept.clone());
            keep(h, env, ctake, of, kind)?;
        }
        for l in lyrics.iter().filter(|l| found[kind].contains(&l.tick)) {
            for w in writes::set_lyric(h, new, l.tick as f64, l.verse, &l.text, l.hyphen, l.extend).writes {
                h.track_set_bytes(new, &format!("{EXT}{}", w.key), &w.value);
            }
        }
        if !h.midi_send(new, track) { return Err("edits: no send made".into()) }
        h.track_value_set(new, "B_MAINSEND", 0.0);
        // (the last closes what the instrument's track closed)
        h.track_value_set(new, "I_FOLDERDEPTH", if i + 1 == made.len() { depth } else { 0.0 });
    }
    h.track_value_set(track, "I_FOLDERDEPTH", 0.0);
    for ((_, take), of) in items.iter().zip(&of) { keep(h, env, *take, of, "")? }
    let ordinary = found.get("");
    for l in lyrics.iter().filter(|l| !ordinary.is_some_and(|o| o.contains(&l.tick)) && made.iter().any(|k| found[k].contains(&l.tick))) {
        for w in writes::set_lyric(h, track, l.tick as f64, l.verse, b"", false, false).writes { h.track_set_bytes(track, &format!("{EXT}{}", w.key), &w.value); }
    }
    h.update_tracks();
    Ok(Out { cut: made.len() as i64, ..Out::default() })
}

#[cfg(test)]
mod tests {
    use super::kind;

    #[test]
    fn what_a_note_is_played_with() {
        assert_eq!([kind(0, 0, 0, 0, 0, 0), kind(0, 3, 0, 1, 8, 1), kind(0, 0, 0, 1, 8, 0), kind(0, 0, 0, 0, 9, 1)], ["", "staccato", "legato", "marcato"]);
        assert_eq!([kind(12, 3, 0, 0, 0, 0), kind(70, 0, 0, 1, 0, 0), kind(99, 0, 3, 0, 0, 0)], ["pizz", "sul pont", "tremolo"]);
    }
}
