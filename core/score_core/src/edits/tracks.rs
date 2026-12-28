//! The edits of the project's time line and tracks, on the host: an empty bar put in (edit.lua's
//! E.insert_bar: docs/HOSTS.md, phase 4, group 4) and a keyboard written on one track split into
//! its hands' tracks (E.split_hands: group 5).

use score_host::{Clip, Host, Item, ItemId, Track};

use super::{Env, Out};
use crate::input;

const NO_MAP: &str = "edits: no time map";
const NO_TRACKS: &str = "edits: no tracks";
const NO_ITEMS: &str = "edits: no items";

/// set_item_end(): a MIDI item made to end at QN qn_end, its start and its MIDI where they are
/// (MIDI_SetItemExtents, given the start it has). REAPER 7.86 may then begin its MIDI a tick early
/// (an item on a tempo change, whose start reads a hair under a beat: a start offset of a tick,
/// every note a tick early), so the take's start offset is put back as it was.
pub fn set_item_end(h: &dyn Host, item: ItemId, take: Option<(Clip, bool)>, qn_end: f64) -> Result<(), String> {
    let midi = take.filter(|&(_, m)| m).map(|(c, _)| c);
    let before = match midi {
        Some(c) => Some((h.clip_value(c, "D_STARTOFFS").ok_or(NO_ITEMS)?, h.clip_qn(c, 0.0).ok_or(NO_ITEMS)?)),
        None => None,
    };
    let pos = h.item_value(item, "D_POSITION").ok_or(NO_ITEMS)?;
    h.item_extents(item, h.time_qn(pos).ok_or(NO_MAP)?, qn_end);
    if let (Some(c), Some((offs, q0))) = (midi, before) {
        if (h.clip_qn(c, 0.0).ok_or(NO_ITEMS)? - q0).abs() > 1e-6 { h.clip_value_set(c, "D_STARTOFFS", offs); }
    }
    Ok(())
}

/// E.insert_bar: an empty bar put in at QN qn, the end of a bar len QN long. Everything from there
/// on moves a bar later, on every track, the tempo and time signature markers too (Host::insert_time),
/// so the bars after it keep their meter and tempo; the new bar lasts as long as the one before it.
/// A MIDI item ending right there (the music so far) is made a bar longer, so that the new bar is
/// its instrument's (the insert alone would leave it as it is), and empty: what its end hid of its
/// take goes (super::uncover). Its take is among those the edit is given (ending_at's).
pub fn insert_bar(h: &dyn Host, env: &mut dyn Env, qn: f64, len: f64) -> Result<Out, String> {
    let t1 = h.qn_time(qn).ok_or(NO_MAP)?;
    let dur = t1 - h.qn_time(qn - len).ok_or(NO_MAP)?;
    let ending = ending_at(h, qn)?;
    for it in &ending {
        let Some((clip, _)) = it.take else { continue };
        let (_, e) = h.clip_span(clip).ok_or(NO_ITEMS)?;
        super::uncover(h, env, clip, e, e + len, false)?;
    }
    if !h.insert_time(t1, dur) { return Err("edits: no time put in".into()) }
    // (its MIDI made longer with it: a looped item doesn't repeat into the new bar)
    for it in ending { set_item_end(h, it.id, it.take, qn + len)? }
    Ok(Out::default())
}
/// the MIDI items ending at QN qn, on every track (insert_bar's)
pub fn ending_at(h: &dyn Host, qn: f64) -> Result<Vec<Item>, String> {
    let t1 = h.qn_time(qn).ok_or(NO_MAP)?;
    let mut ending = Vec::new();
    for t in 0..h.track_count().ok_or(NO_TRACKS)? {
        let Some(track) = h.track_at(t) else { continue };
        for it in h.items(track).ok_or(NO_ITEMS)? {
            if it.take.is_some_and(|(_, midi)| midi) && (it.pos + it.len - t1).abs() < 1e-6 { ending.push(it) }
        }
    }
    Ok(ending)
}

/// the notation lanes a track's takes keep (LN.of's list: N.READ_CCS and its dynamics CC)
pub fn lane_text() -> Vec<u8> {
    input::READ_CCS.iter().chain([&crate::codes::CC_DYNAMICS]).map(|c| c.to_string()).collect::<Vec<_>>().join(",").into_bytes()
}

/// a take's notes of one hand kept (upper: from middle C up, `shift` applied), the others deleted
fn keep(env: &mut dyn Env, clip: Clip, upper: bool, shift: f64) {
    let st = env.stage(clip);
    for i in (0..st.notes.len()).rev() {
        if (st.notes[i].pitch as f64 + shift >= 60.0) != upper { st.delete(i); }
    }
    env.sort(clip);
}

/// the keyboard's settings of a grand staff, taken off the track that becomes the right hand
const GRAND_KEYS: [&str; 4] = ["clef", "clef_upper", "clef_lower", "group"];
/// the take values a copy keeps: spellings, staccato lengths
const COPIED_KEYS: [&str; 2] = ["ScoreEditor.spell", "ScoreEditor.written"];

/// E.split_hands: a keyboard instrument written on one track (a grand staff) split into a folder
/// named after it, holding the track itself as "R.H." (the notes of the upper staff: from middle C
/// up, `shift` applied) and a new "L.H." track (the others; its items are copies, CCs included). L.H.
/// sends its MIDI to R.H., whose instrument plays both, and not to the folder (that would double its
/// notes in an ensemble). lanes: whether the notation lanes are on. A folder track isn't
/// split.
pub fn split_hands(h: &dyn Host, env: &mut dyn Env, track: Track, shift: f64, lanes: bool) -> Result<Out, String> {
    if h.track_value(track, "I_FOLDERDEPTH").ok_or(NO_TRACKS)? >= 1.0 { return Err("edits: a folder track".into()) }
    let idx = (h.track_value(track, "IP_TRACKNUMBER").ok_or(NO_TRACKS)? + 0.5).floor() as i32 - 1;
    let depth = h.track_value(track, "I_FOLDERDEPTH").ok_or(NO_TRACKS)?;
    let name = h.track_name_bytes(track).ok_or(NO_TRACKS)?;
    let folder = h.track_insert(idx).ok_or("edits: no track made")?;          // the folder, above
    split_rest(h, env, track, folder, idx, depth, &name, shift, lanes)?;
    Ok(Out::default())
}

#[allow(clippy::too_many_arguments)]
fn split_rest(h: &dyn Host, env: &mut dyn Env, track: Track, folder: Track, idx: i32, depth: f64, name: &[u8], shift: f64,
              lanes: bool) -> Result<(), String> {
    let left = h.track_insert(idx + 2).ok_or("edits: no track made")?;        // the left hand, below
    h.track_name_set(folder, name);
    h.track_name_set(track, b"R.H.");
    h.track_name_set(left, b"L.H.");
    h.track_value_set(folder, "I_FOLDERDEPTH", 1.0);
    h.track_value_set(track, "I_FOLDERDEPTH", 0.0);
    h.track_value_set(left, "I_FOLDERDEPTH", depth - 1.0);    // (closes the folder, and what the track closed)
    let (own_lanes, left_lanes) = if lanes { (Some(lane_text()), Some(lane_text())) } else { (None, None) };
    for it in h.items(track).ok_or(NO_ITEMS)? {
        let Some((take, true)) = it.take else { continue };
        let (copy, ctake) = h.midi_item_new(left, it.pos, it.pos + it.len).ok_or("edits: no item made")?;
        h.item_set(copy, "B_LOOPSRC", it.loop_src);           // (as the original)
        env.give(take, own_lanes.clone());
        env.lanes_commit(take);                                // (its MIDI read whole: its view written first)
        let raw = h.midi_raw(take).ok_or("edits: no MIDI")?;
        env.give(ctake, left_lanes.clone());
        env.lanes_replaced(ctake);                             // (its MIDI replaced whole: its lanes made from it)
        h.set_midi_raw(ctake, &raw);
        for k in COPIED_KEYS {
            let v = h.clip_get_bytes(take, k).unwrap_or_default();
            h.clip_set(ctake, k, &String::from_utf8_lossy(&v));
        }
        keep(env, take, true, shift);
        keep(env, ctake, false, shift);
    }
    if !h.midi_send(left, track) { return Err("edits: no send made".into()) }
    h.track_value_set(left, "B_MAINSEND", 0.0);
    for k in GRAND_KEYS { h.track_set(track, &format!("ScoreEditor.{k}"), ""); }
    h.update_tracks();
    Ok(())
}
