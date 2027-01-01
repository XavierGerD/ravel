//! A keyboard's track split into its hands' (core/score_core/src/edits/tracks.rs, the act "split_hands"), on random
//! projects: one to three tracks, in a folder or not, named or not, the player on it or not; one to three items on
//! it, back to back or apart, looped or not; notes on both sides of middle C on both channels, CCs, the takes' data;
//! a tempo change or not. Each split two tracks more and one undo step keeping everything; a folder isn't split.
use crate::common;
use common::*;

/// the keyboard's take: notes around middle C on both channels (some overlapping one of their pitch), CCs with shapes
fn fill(r: &mut Rng) -> (Vec<N>, Vec<C>) {
    let mut notes = vec![];
    for _ in 0..r.int(0, 16) {
        let (s, len) = (r.int(0, 15) * 240, r.pick(&[240, 480, 960, 120]));
        let x = N { sel: r.once_in(0.4), ..n(s, s + len, r.int(40, 84) as i32).vel(r.int(1, 127) as i32).chan(r.once_in(0.2) as i32) };
        notes.push(x);
        if r.once_in(0.1) { notes.push(n(s + 120, s + len + 240, x.p).vel(90).chan(x.chan)) }
    }
    notes.sort_by_key(|n| (n.s, n.p));
    let mut ccs: Vec<C> = (0..r.int(0, 6)).map(|_| C { shape: r.pick(&[0, 0, 1, 2]), chan: r.once_in(0.3) as i32, ..cc(r.int(0, 15) * 240, r.pick(&[11, 1, 15, 16, 64, 20]), r.int(0, 127) as i32) }).collect();
    ccs.sort_by_key(|c| c.t);
    (notes, ccs)
}
/// what the editor keeps with a take: spellings, written lengths, voices
fn data(r: &mut Rng, it: Item) -> Item {
    let kp = |n: &N| n.p + 128 * n.chan;
    let (mut spell, mut written, mut voice) = (vec![], vec![], vec![]);
    for x in &it.notes {
        if r.once_in(0.3) { spell.push(format!("{}:{}:{}", x.s, x.p, r.int(0, 6))) }
        if r.once_in(0.3) { written.push(format!("{}:{}:{}:{}", x.s, kp(x), r.int(1, 1200), x.e - x.s)) }
        if r.once_in(0.15) { voice.push(format!("{}:{}", x.s, x.p)) }
    }
    let mut it = it;
    for (k, l, p) in [("spell", spell, 0.8), ("written", written, 0.7), ("voice", voice, 0.5)] { if r.once_in(p) { it = it.data(k, &l.join(" ")) } }
    it
}
/// a seed's project: the keyboard's track, others around it; its place
fn random(r: &mut Rng) -> (Project, usize) {
    let mut at = r.pick(&[0.0, 0.0, 2.0]);
    let items: Vec<Item> = (0..r.int(1, 3)).map(|_| {
        let len = r.pick(&[4.0, 8.0, 6.0]);
        let looped = r.once_in(0.5);
        let (notes, ccs) = fill(r);
        let it = data(r, Item { pos: at, len, loop_src: looped as i32 as f64, ..item(at, len, &notes).ccs(&ccs) });
        at += len + r.pick(&[0.0, 0.0, 2.0]);
        it
    }).collect();
    let mut key = track(r.pick(&["Piano", "Harp", ""]), items);
    if r.once_in(0.3) { key = key.fx(&[fx("Sample Player", &[0.0, 0.0, r.pick(&[0.0, 1.0, 2.0])])]) }
    for k in ["clef", "clef_upper", "clef_lower", "group", "dynamics_staff"] { if r.once_in(0.5) { key = key.data(k, r.pick(&["treble", "bass", "1", "brace"])) } }
    let other = track("Flute", vec![item(0.0, 4.0, &[n(0, 480, 72).vel(90)])]);
    let (tracks, at) = match r.int(1, 4) {
        1 => (vec![key], 0),
        2 => (vec![other, key], 1),
        3 => (vec![track("Strings", vec![]), other.within(0), key.within(0)], 2),       // (the last of a folder: it closes it)
        _ => (vec![key, other.within(0)], 0),                                          // (a folder itself: not split)
    };
    let mut p = project(tracks);
    if r.once_in(0.3) { p = p.markers(&[mk(r.pick(&[2.0, 3.0]), r.pick(&[90.0, 144.0]), 0, 0)]) }
    (p, at)
}
/// the editor's act on a project's tracks as if its score showed them (no layout), its error
fn act(d: &Daw, name: &str, facts: Value) -> Result<(), String> {
    let h = d.file;
    let keys: Vec<String> = (0..h.track_count().unwrap()).map(|i| {
        let k = format!("test {i}");
        let input = c(&json!({ "name": k, "guid": h.track_guid(h.track_at(i).unwrap()).unwrap() }).to_string());
        assert_eq!(unsafe { score_ffi::ScoreCore_SetInput(c(&k).as_ptr(), input.as_ptr()) }, 1);
        k
    }).collect();
    unsafe { score_ffi::ScoreCore_SetOrder(c(&keys.join("\n")).as_ptr()) };
    let mut op = json!({ "id": 4242, "act": name, "shown": true });
    for (k, v) in facts.as_object().unwrap() { op[k] = v.clone() }
    let r = unsafe { score_ffi::ScoreCore_EditorAct(c(&op.to_string()).as_ptr()) };
    if r.is_null() { Err(unsafe { text(score_ffi::ScoreCore_Error()) }) } else { Ok(()) }
}
fn shift(seed: u64) -> Value { match Rng::new(seed * 7919 + 13).int(0, 4) { 0 => Value::Null, k => json!([0, 12, -12, 5][k as usize - 1]) } }

#[test]
fn a_keyboard_split_into_its_hands() {
    let _one = alone();
    let (mut splits, mut folders) = (0, 0);
    for seed in 1..=200 {
        let (p, key) = random(&mut Rng::new(seed));
        let d = Daw::bare(&p);
        let h = d.file;
        let (count, steps) = (h.track_count().unwrap(), h.undo_names().len());
        let folder = h.track_value(h.track_at(key as i32).unwrap(), "I_FOLDERDEPTH").unwrap() >= 1.0;
        act(d, "split_hands", json!({ "track": key, "shift": shift(seed) })).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        if folder {
            folders += 1;
            assert_eq!((h.track_count().unwrap(), h.undo_names().len()), (count, steps), "seed {seed}: a folder split");
        } else {
            splits += 1;
            assert_eq!(h.track_count().unwrap(), count + 2, "seed {seed}: the hands' tracks made");
            assert_eq!((h.undo_names().len(), h.undo_flags()), (steps + 1, -1), "seed {seed}: one undo step, keeping everything");
        }
    }
    assert!(splits > 50 && folders > 10, "{splits} splits, {folders} folders");
}

#[test]
fn no_send_made() {
    let _one = alone();
    let mut seed = 1;
    let (p, key) = loop {
        let (p, key) = random(&mut Rng::new(seed));
        if !(key == 0 && p.tracks.len() > 1 && p.tracks[1].parent == Some(0)) { break (p, key) }
        seed += 1;
    };
    let d = Daw::bare(&p);
    d.no_sends.set(true);
    act(d, "split_hands", json!({ "track": key, "shift": shift(seed) })).unwrap();
    let st = call!(ScoreCore_EditorState);
    let said = str_of(&st["message"]);
    assert!(said.starts_with("Edit failed:") && said.contains("send"), "the edit fails, and it's said: {st}");
}
