//! The layout's undo mirror (its steps: undo.rs): REAPER keeps
//! no undo of a project's ExtState, so the layout's settings there are mirrored on the master
//! track (its P_EXT, which every undo point that keeps the tracks' settings keeps); after an undo
//! or redo, the mirror is copied back into the project. Here: the mirror's format, the mirror
//! written, and the copying back (start, poll), through `Host`. The steps a layout write opens
//! and their flags are undo.rs's, which owns this.
//!
//! The writes go to REAPER itself, past the Lua's wrappers, as the Lua's own `api.*` did.

use score_host::{Host, Track};

pub const SECTION: &str = "ScoreEditor";
/// the mirror on the master track (its P_EXT:<FIELD>)
pub const FIELD: &str = "ScoreEditor.layout_state";
/// the project's layout before the first mirror (an undo point older than it restores this)
pub const BASELINE: &str = "layout_baseline";
/// the project's layout settings, in the mirror's order
/// (new ones at the end: a mirror made before has only the first ones)
pub const KEYS: [&str; 32] = ["line_gaps", "breaks", "hide_staves", "hidden_marks", "bar_widths", "bar_numbers",
    "bar_numbers_dy", "credit_title", "credit_subtitle", "credit_composer", "credit_lyricist",
    "written", "score_key", "note_spacing", "staff_mm", "default_staff_gap", "default_group_gap",
    "keys", "unmeasured", "part", "part_layouts", "repeats", "paper_w", "paper_h", "margin", "bar_places", "cue_scale", "note_space",
    "stem_len", "bar_room", "line_before", "line_after"];
/// how many of them every mirror has
const FIRST: usize = 17;

fn project(h: &dyn Host, key: &str) -> Vec<u8> { h.project_get_bytes(SECTION, key).unwrap_or_default() }

/// the project's layout as the mirror keeps it: "1;" and each value as <length>:<bytes>
pub fn encode(h: &dyn Host) -> Vec<u8> {
    let mut out = b"1;".to_vec();
    for key in KEYS {
        let v = project(h, key);
        out.extend_from_slice(v.len().to_string().as_bytes());
        out.push(b':');
        out.extend_from_slice(&v);
    }
    out
}

/// a mirror read: each key's value (those it has: an older one's, fewer); None when it isn't one (not all of it, or more)
pub fn decode(text: &[u8]) -> Option<Vec<(&'static str, Vec<u8>)>> {
    let rest = text.strip_prefix(b"1;")?;
    let mut pos = 0;
    let mut out = Vec::with_capacity(KEYS.len());
    for (i, key) in KEYS.into_iter().enumerate() {
        if i >= FIRST && pos == rest.len() { break }
        let digits = rest[pos..].iter().take_while(|c| c.is_ascii_digit()).count();
        if digits == 0 || rest.get(pos + digits) != Some(&b':') { return None }
        let len: usize = std::str::from_utf8(&rest[pos..pos + digits]).ok()?.parse().ok()?;
        let at = pos + digits + 1;
        if at + len > rest.len() { return None }
        out.push((key, rest[at..at + len].to_vec()));
        pos = at + len;
    }
    (pos == rest.len()).then_some(out)
}

/// what the mirror knows: the master track it is on, and what it last wrote or read there
#[derive(Debug, Default, Clone)]
pub struct History { pub master: Option<Track>, pub saved: Vec<u8> }

/// the project's baseline: as kept, or the layout now kept as it (when none is, or it isn't one)
fn baseline(h: &dyn Host) -> (Vec<u8>, Option<Vec<(&'static str, Vec<u8>)>>) {
    let b = project(h, BASELINE);
    if let Some(v) = decode(&b) { return (b, Some(v)) }
    let b = encode(h);
    h.project_set_bytes(SECTION, BASELINE, &b);
    (b, None)
}

impl History {
    /// H.start: the mirror read into the project (else the project mirrored), the baseline kept
    pub fn start(h: &dyn Host) -> Result<History, String> {
        let master = h.master_track().ok_or("history: no master track")?;
        let text = h.track_get_bytes(master, FIELD).unwrap_or_default();
        let (_, existing) = baseline(h);
        let mut hs = History { master: Some(master), saved: Vec::new() };
        match decode(&text).or(existing) {
            Some(values) => {
                let whole = values.len() == KEYS.len();
                for (key, v) in values { h.project_set_bytes(SECTION, key, &v); }
                hs.saved = text;
                if !whole { hs.mirror(h) }
            }
            None => hs.mirror(h),
        }
        Ok(hs)
    }

    /// the project's layout mirrored on the master track
    pub fn mirror(&mut self, h: &dyn Host) {
        self.saved = encode(h);
        if let Some(m) = self.master { h.track_set_bytes(m, FIELD, &self.saved); }
    }

    /// H.poll (the Lua checks first that no layout step is open): the mirror changed (an undo, a
    /// redo, another project): copied back into the project; whether it was
    pub fn poll(&mut self, h: &dyn Host) -> bool {
        let Some(current) = h.master_track() else { return false };
        let text = h.track_get_bytes(current, FIELD).unwrap_or_default();
        if Some(current) == self.master && text == self.saved { return false }
        // (another project: its own baseline, made when it has none; the same: as kept)
        let (base, _) = if Some(current) != self.master { baseline(h) } else { (project(h, BASELINE), None) };
        self.master = Some(current);
        // (an undo point older than the mirror itself: the layout before the first layout command)
        let values = decode(&text).or_else(|| if text.is_empty() { decode(&base) } else { None });
        match values {
            Some(values) => {
                for (key, v) in values {
                    if project(h, key) != v { h.project_set_bytes(SECTION, key, &v); }
                }
                self.saved = text;
            }
            None => self.mirror(h),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake { proj: RefCell<HashMap<String, Vec<u8>>>, track: RefCell<HashMap<String, Vec<u8>>>, master: usize }
    impl Host for Fake {
        fn clip_get(&self, _: score_host::Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: score_host::Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: score_host::Clip) -> Option<String> { None }
        fn ccs(&self, _: score_host::Clip) -> Vec<score_host::Cc> { Vec::new() }
        fn cc_insert(&self, _: score_host::Clip, _: &score_host::Cc) -> bool { false }
        fn cc_delete(&self, _: score_host::Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: score_host::Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: score_host::Clip) {}
        fn project_get_bytes(&self, s: &str, k: &str) -> Option<Vec<u8>> {
            self.proj.borrow().get(&format!("{s}/{k}")).filter(|v| !v.is_empty()).cloned()
        }
        fn project_set_bytes(&self, s: &str, k: &str, v: &[u8]) -> bool { self.proj.borrow_mut().insert(format!("{s}/{k}"), v.to_vec()); true }
        fn master_track(&self) -> Option<Track> { Some(Track(self.master as *mut _)) }
        fn track_get_bytes(&self, _: Track, k: &str) -> Option<Vec<u8>> { self.track.borrow().get(k).filter(|v| !v.is_empty()).cloned() }
        fn track_set_bytes(&self, _: Track, k: &str, v: &[u8]) -> bool { self.track.borrow_mut().insert(k.into(), v.to_vec()); true }
    }

    #[test]
    fn encoded_and_decoded() {
        let f = Fake { master: 8, ..Default::default() };
        f.project_set_bytes(SECTION, "breaks", b"0:page");
        f.project_set_bytes(SECTION, "credit_title", "T\u{e9}: 12;\nx".as_bytes());
        let e = encode(&f);
        assert!(e.starts_with(b"1;0:6:0:page0:"));
        let d = decode(&e).unwrap();
        assert_eq!(d.len(), KEYS.len());
        // (an older mirror: without the keys added since)
        assert_eq!(decode(&e[..e.len() - 2 * (KEYS.len() - FIRST)]).map(|d| d.len()), Some(FIRST));
        assert_eq!(d[1], ("breaks", b"0:page".to_vec()));
        assert_eq!(d[7].1, "T\u{e9}: 12;\nx".as_bytes());
        assert!(decode(&e[..e.len() - 1]).is_none() && decode(b"1;0:0:").is_none());
        assert!(decode(&[e.clone(), b"x".to_vec()].concat()).is_none());
        assert!(decode(b"2;").is_none());
    }

    #[test]
    fn started_polled_and_restored() {
        let f = Fake { master: 8, ..Default::default() };
        f.project_set_bytes(SECTION, "staff_mm", b"6");
        let mut h = History::start(&f).unwrap();
        assert_eq!(f.track.borrow().get(FIELD), Some(&h.saved));                 // (mirrored)
        assert!(decode(&f.project_get_bytes(SECTION, BASELINE).unwrap()).is_some());
        assert!(!h.poll(&f));
        // (an undo: the mirror as it was before staff_mm was set)
        f.project_set_bytes(SECTION, "staff_mm", b"");
        let before = encode(&f);
        f.project_set_bytes(SECTION, "staff_mm", b"6");
        f.track_set_bytes(Track(8 as *mut _), FIELD, &before);
        assert!(h.poll(&f));
        assert_eq!(f.project_get_bytes(SECTION, "staff_mm"), None);
        // (an undo point older than the mirror: the baseline)
        f.track_set_bytes(Track(8 as *mut _), FIELD, b"");
        assert!(h.poll(&f));
        assert_eq!(f.project_get_bytes(SECTION, "staff_mm").as_deref(), Some(&b"6"[..]));
    }
}
