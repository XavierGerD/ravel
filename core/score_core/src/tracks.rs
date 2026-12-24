//! Which tracks the score shows (score/source.lua's S.tracks and S.midi_tracks, ported:
//! docs/HOSTS.md, phase 3), read through the host. Every track is a staff's, one with nothing on it
//! yet too; never a folder (an ensemble's hosts what its children play, a keyboard's
//! holds its hands). Every such
//! track not hidden is shown. The answer names each track by its
//! index in the project (Lua can't be handed a track).

use score_host::{Host, Track};

const EXT: &str = "ScoreEditor.";

/// a track the score can show: any but a folder
fn is_staff(h: &dyn Host, t: Track) -> Result<bool, String> {
    Ok(h.track_value(t, "I_FOLDERDEPTH").ok_or("tracks: no folder depth")? != 1.0)
}

/// the project's tracks, by index
fn all(h: &dyn Host) -> Result<Vec<(i32, Track)>, String> {
    let n = h.track_count().ok_or("tracks: no track count")?;
    Ok((0..n).filter_map(|i| h.track_at(i).map(|t| (i, t))).collect())
}

/// S.midi_tracks: every staff's track in project order, with its name and folder depth
pub fn midi_tracks(h: &dyn Host) -> Result<Vec<(i32, Track, Vec<u8>, i32)>, String> {
    let mut out = Vec::new();
    for (i, t) in all(h)? {
        if !is_staff(h, t)? { continue }
        let (mut depth, mut p) = (0, h.track_parent(t));
        while let Some(x) = p { depth += 1; p = h.track_parent(x); }
        out.push((i, t, h.track_name_bytes(t).unwrap_or_default(), depth));
    }
    Ok(out)
}

/// S.tracks: the tracks shown, in project order: every staff's not hidden
pub fn tracks(h: &dyn Host) -> Result<Vec<i32>, String> {
    let hidden = |t: Track| h.track_get_bytes(t, &format!("{EXT}hidden")).as_deref() == Some(b"1");
    Ok(midi_tracks(h)?.into_iter().filter(|e| !hidden(e.1)).map(|e| e.0).collect())
}

/// the answer for ScoreCore_SourceTracks ("tracks": "return { index, ... }")
pub fn read_lua(h: &dyn Host, what: &str) -> Result<String, String> {
    let mut out = String::from("return {");
    match what {
        "tracks" => for i in tracks(h)? { out.push_str(&format!("{i},")) },
        _ => return Err(format!("tracks: no reader {what}")),
    }
    out.push('}');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use score_host::{Cc, Clip};

    /// four tracks with nothing on them: a folder, its last child, one hidden, one more
    struct Empty;
    impl Host for Empty {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn track_count(&self) -> Option<i32> { Some(4) }
        fn track_at(&self, i: i32) -> Option<Track> { Some(Track((i as usize + 1) as *mut _)) }
        fn track_value(&self, t: Track, _: &str) -> Option<f64> { Some([1.0, -1.0, 0.0, 0.0][t.0 as usize - 1]) }
        fn track_instrument(&self, _: Track) -> Option<i32> { Some(-1) }
        fn track_get_bytes(&self, t: Track, k: &str) -> Option<Vec<u8>> { (k == "ScoreEditor.hidden" && t.0 as usize == 3).then(|| b"1".to_vec()) }
    }

    #[test]
    fn every_track_but_folders_and_those_hidden() {
        assert_eq!(tracks(&Empty).unwrap(), [1, 3]);
        assert_eq!(midi_tracks(&Empty).unwrap().iter().map(|e| e.0).collect::<Vec<_>>(), [1, 2, 3], "Instrument Setup's: the hidden one too");
    }
}
