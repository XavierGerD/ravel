//! The bar menus' items (was Score Editor.lua's time_signature_menu, key_menu and bar_items), each with
//! the act it does (menus.rs's Item; score_menus.rs opens them); the dialogs of a bar's time signature
//! and tempo and of a rit. (bar_acts.rs and tempo_acts.rs ask them) and how what's typed in them is
//! read; the beat in force at a place and the tempo "a tempo" goes back to there.

use score_host::Host;
use serde_json::{json, Value};

use crate::edits::tempo::qpm_at;
use crate::menus::{ottava_items, Item};
use crate::model::compound;
use crate::project::{self, num_eq};
use crate::tempo::tempo_marks;
use crate::theory::{key_name, TPQ};
use crate::time_symbols::{self, Sym};
use crate::track::{tonumber, Num};

/// the time signatures the menu offers (METERS)
pub const METERS: [(i64, i64); 13] = [(2, 4), (3, 4), (4, 4), (5, 4), (6, 4), (2, 2), (3, 2), (3, 8), (5, 8), (6, 8), (7, 8), (9, 8), (12, 8)];
/// a tempo's beat as typed, in quarter notes (PV.BEATS; F52); q, h and h. whole numbers, as the Lua's
pub const BEATS: [(&str, Num); 6] = [("e", Num::F(0.5)), ("e.", Num::F(0.75)), ("q", Num::I(1)), ("q.", Num::F(1.5)), ("h", Num::I(2)), ("h.", Num::I(3))];

/// PV.beat_name: the name of a beat (quarter notes), "q" when none is it
pub fn beat_name(b: f64) -> &'static str {
    BEATS.iter().find(|(_, v)| (v.f() - b).abs() < 1e-6).map_or("q", |(k, _)| k)
}

/// measure m's (0-based) start (QN) and time signature
fn measure(h: &dyn Host, m: i64) -> Result<(f64, i64, i64), String> {
    let (qs, _, num, den) = h.measure(m as i32).ok_or("bars: no time map")?;
    Ok((qs, num as i64, den as i64))
}

/// PV.default_beat: the beat a tempo at QN q counts by default (compound time: a dotted quarter)
pub fn default_beat(h: &dyn Host, q: f64) -> Result<Num, String> {
    let (m, _, _) = h.qn_measure(q + 1e-9).ok_or("bars: no time map")?;
    let (_, num, den) = measure(h, m as i64 - 1)?;
    Ok(if compound(num, den) { Num::F(1.5) } else { Num::I(1) })
}

/// what the ramp's dialog calls a beat's notes
fn beat_words(b: f64) -> &'static str {
    match beat_name(b) { "e" => "8th", "e." => "dotted 8th", "q." => "dotted quarter", "h" => "half", "h." => "dotted half", _ => "quarter" }
}

/// PV.beat_at: the beat in force at QN q: the last tempo marking's at or before q (its beat set by
/// hand, or none), else the default; the markings the score's (up to its end, `stop` ticks: the
/// last rebuild's), none without one
pub fn beat_at(h: &dyn Host, stop: Option<f64>, q: f64) -> Result<Num, String> {
    let mut beat = None;
    if let Some(stop) = stop {
        for tp in tempo_marks(h, stop)? {
            if tp.kind == "metro" && tp.qn.f() <= q + 1e-6 { beat = tp.beat }
        }
    }
    match beat {
        Some(b) => Ok(b),
        None => default_beat(h, q),
    }
}

/// the tempo (quarter notes per minute) "a tempo" at QN q goes back to: the one before the last
/// rit. / accel. before q, none without one
pub fn a_tempo(h: &dyn Host, stop: Option<f64>, q: f64) -> Result<Option<f64>, String> {
    let mut back = None;
    let Some(stop) = stop else { return Ok(None) };
    for tp in tempo_marks(h, stop)?.iter().filter(|tp| (tp.tick as f64) < q * TPQ as f64 - 0.5) {
        match tp.kind {
            "rit" | "accel" => back = back.or(tp.qpm),
            "metro" | "atempo" => back = None,
            _ => {}
        }
    }
    Ok(back)
}

/// the time signatures for bar m (0-based), the one there checked, common and cut time, and one typed
pub fn times(h: &dyn Host, m: i64) -> Result<Vec<Item>, String> {
    let (_, num, den) = measure(h, m)?;
    let sym = time_symbols::at(h, m);
    let mut out: Vec<Item> = METERS.iter()
        .map(|&(a, b)| Item::act(format!("{a}/{b}"), "time_signature", json!({ "m": m, "num": a, "den": b })).when((a, b) == (num, den) && sym.is_none())).collect();
    for (s, label) in [(Sym::Common, "Common time (C)"), (Sym::Cut, "Cut time (alla breve)")] {
        let (a, b) = s.sig();
        out.push(Item::act(label, "time_signature", json!({ "m": m, "num": a, "den": b, "sym": s.name() })).when(sym == Some(s)));
    }
    out.push(Item::act("Other...", "time_signature", json!({ "m": m })));
    Ok(out)
}
pub fn time_item(h: &dyn Host, m: i64) -> Result<Item, String> { Ok(Item::sub(format!("Time signature at bar {}", m + 1), times(h, m)?)) }

/// the keys for bar m (major / minor), the change there checked, and it taken out
pub fn keys(h: &dyn Host, m: i64) -> Vec<Item> {
    let here = project::key_changes(h).into_iter().filter(|k| num_eq(k.0, Num::I(m))).last();
    let mut keys: Vec<Item> = (-7..=7).map(|k| {
        let label = format!("{} / {}", key_name(k, false).unwrap_or_default(), key_name(k, true).unwrap_or_default());
        Item::act(label, "key", json!({ "m": m, "fifths": k })).when(here.is_some_and(|h| num_eq(h.1, Num::I(k))))
    }).collect();
    if here.is_some() { keys.push(Item::act("Remove this key change", "key", json!({ "m": m }))) }
    keys
}
pub fn key_item(h: &dyn Host, m: i64) -> Item { Item::sub(format!("Key signature at bar {}", m + 1), keys(h, m)) }

/// what a bar's menu starts with: its time signature, tempo and key, 8va / 8vb over the bars selected
pub fn bar_items(h: &dyn Host, m: i64) -> Result<Vec<Item>, String> {
    Ok(vec![time_item(h, m)?, Item::act(format!("Tempo at bar {}...", m + 1), "tempo", json!({ "m": m })), key_item(h, m),
            Item::sub("8va / 8vb over the selected bars", ottava_items())])
}

/// a dialog an act asks, its OK the act with what was typed: a field { label, its text, extra width }
fn dialog(act: &str, bar: i64, title: &str, fields: Value) -> Value { json!({ "act": act, "facts": { "m": bar }, "title": format!("{title} at bar {}", bar + 1), "fields": fields }) }

/// the time signature typed for bar m: the one in force
pub fn time_dialog(h: &dyn Host, m: i64) -> Result<Value, String> {
    let (_, num, den) = measure(h, m)?;
    let now = time_symbols::at(h, m).map_or_else(|| format!("{num}/{den}"), |s| s.typed().to_string());
    Ok(dialog("time_signature", m, "Time signature", json!([["Time signature (e.g. 7/8, C or C|)", now, 40]])))
}
/// what's wrong with a time signature typed
pub const TIME_PROBLEM: &str = "Write the time signature as two numbers, e.g. 7/8 (the lower one 1, 2, 4, 8, 16 or 32), or C for common time and C| for cut time.";

/// a time signature typed: two numbers (time_input), or C (common time) or C| or ¢ (cut time), either case
pub fn time_typed(csv: &[u8]) -> Option<(i64, i64, Option<Sym>)> {
    let t = String::from_utf8_lossy(csv);
    let sym = match t.trim().to_ascii_uppercase().as_str() { "C" => Some(Sym::Common), "C|" | "¢" => Some(Sym::Cut), _ => None };
    if let Some(s) = sym { let (n, d) = s.sig(); return Some((n, d, Some(s))) }
    time_input(csv).map(|(n, d)| (n, d, None))
}

/// other_time_signature's reading of what's typed: "^%s*(%d+)%s*/%s*(%d+)%s*$", 1..64 over 1, 2,
/// 4, 8, 16 or 32; None otherwise
pub fn time_input(csv: &[u8]) -> Option<(i64, i64)> {
    let sp = |c: u8| matches!(c, b' ' | 9..=13);
    let skip = |i: usize| i + csv[i.min(csv.len())..].iter().take_while(|&&c| sp(c)).count();
    let digits = |i: usize| i + csv[i.min(csv.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    let a0 = skip(0);
    let a1 = digits(a0);
    if a1 == a0 { return None }
    let s = skip(a1);
    if csv.get(s) != Some(&b'/') { return None }
    let b0 = skip(s + 1);
    let b1 = digits(b0);
    if b1 == b0 || skip(b1) != csv.len() { return None }
    let a = tonumber(&csv[a0..a1])?;
    let b = tonumber(&csv[b0..b1])?;
    let (Num::I(a), Num::I(b)) = (a, b) else { return None };      // (past i64: a float, too big anyway)
    ((1..=64).contains(&a) && [1, 2, 4, 8, 16, 32].contains(&b)).then_some((a, b))
}

/// what's typed for a tempo: "^%s*([^,]-)%s*,%s*(.-)%s*$" (the beat, the beats per minute), the beat
/// one of BEATS (any case), the number "^([%d%.]+)$" in 1..960; its beat and number
fn beat_and_number(csv: &[u8]) -> Option<(Num, Num)> {
    let sp = |c: u8| matches!(c, b' ' | 9..=13);
    let start = csv.iter().position(|&c| !sp(c)).unwrap_or(csv.len());
    let comma = start + csv[start..].iter().position(|&c| c == b',')?;
    let mut b_end = comma;
    while b_end > start && sp(csv[b_end - 1]) { b_end -= 1 }
    let rest = &csv[comma + 1..];
    let n0 = rest.iter().position(|&c| !sp(c)).unwrap_or(rest.len());
    let n1 = rest.iter().rposition(|&c| !sp(c)).map_or(n0, |i| i + 1).max(n0);
    let name = csv[start..b_end].to_ascii_lowercase();
    let beat = BEATS.iter().find(|(k, _)| k.as_bytes() == name.as_slice())?.1;
    Some((beat, bpm_of(&rest[n0..n1])?))
}

fn mul(a: Num, b: Num) -> Num {
    match (a, b) {
        (Num::I(a), Num::I(b)) => Num::I(a.wrapping_mul(b)),
        _ => Num::F(a.f() * b.f()),
    }
}

/// a tempo as it's written: whole, else with two decimals
fn tempo_number(v: f64) -> String {
    let r = (v + 0.5).floor();
    if (v - r).abs() < 0.005 { format!("{}", r as i64) } else { project::c_f(v, 2) }
}
/// a number typed, digits and dots ("^([%d%.]+)$"), in 1..960
fn bpm_of(t: &[u8]) -> Option<Num> {
    if t.is_empty() || !t.iter().all(|&c| c.is_ascii_digit() || c == b'.') { return None }
    tonumber(t).filter(|v| v.f() >= 1.0 && v.f() <= 960.0)
}

/// the tempo typed for bar m: the one there, counted in the beat set for it by hand, else in the one
/// in force (stop: where the score ends, ticks)
pub fn tempo_dialog(h: &dyn Host, stop: Option<f64>, m: i64) -> Result<Value, String> {
    let (qs, _, _) = measure(h, m)?;
    let set = project::tempo_beats(h)?.into_iter().find(|(q, _)| (q.f() - qs).abs() < 1e-4).map(|e| e.1);
    let unit = match set { Some(b) => b, None => beat_at(h, stop, qs)? };
    let bpm = tempo_number(qpm_at(h, qs)? / unit.f());
    Ok(dialog("tempo", m, "Tempo", json!([["Beat (q, q., h, h., e, e.)", beat_name(unit.f()), 40], ["Beats per minute", bpm]])))
}
/// a tempo as typed for a bar: the bar's start (quarter notes), the quarter notes a minute, the beat
/// to keep (none: the default there)
#[derive(Debug, PartialEq)]
pub struct Tempo { pub start: f64, pub qpm: Num, pub store: Option<Num> }
/// ("beat,number"; none: not a tempo)
pub fn tempo_input(h: &dyn Host, m: i64, csv: &str) -> Result<Option<Tempo>, String> {
    let Some((beat, v)) = beat_and_number(csv.as_bytes()) else { return Ok(None) };
    let (start, _, _) = measure(h, m)?;
    let store = if num_eq(beat, default_beat(h, start)?) { None } else { Some(beat) };
    Ok(Some(Tempo { start, qpm: mul(v, beat), store }))
}
/// what's wrong with a tempo typed
pub const TEMPO_PROBLEM: &str = "Write the beat (q, q., h, h., e or e.: a dot for a dotted note) and the beats per minute, e.g. q. and 60.";

/// a rit. (dir below 0) or an accel. from QN q on: the beat in force there, the tempo it starts from
/// (that beat's notes a minute)
pub struct Ramp { dir: i64, beat: f64, from: f64 }
impl Ramp {
    pub fn at(h: &dyn Host, stop: Option<f64>, dir: i64, q: f64) -> Result<Ramp, String> {
        let beat = beat_at(h, stop, q)?.f();
        Ok(Ramp { dir, beat, from: qpm_at(h, q)? / beat })
    }
    fn name(&self) -> &'static str { if self.dir < 0 { "rit." } else { "accel." } }
    /// the tempo suggested
    fn guess(&self) -> String { tempo_number(self.from * if self.dir < 0 { 0.75 } else { 1.25 }) }
    /// its dialog, over q1 to q2: the tempo it reaches
    pub fn dialog(&self, q1: f64, q2: f64) -> Value {
        json!({ "act": "ramp", "facts": { "dir": self.dir, "q1": q1, "q2": q2 }, "title": format!("{} from {}", self.name(), tempo_number(self.from)),
                "fields": [[format!("Tempo it reaches ({} notes per minute)", beat_words(self.beat)), self.guess(), 60]] })
    }
    /// the tempo typed, in quarter notes a minute (none: not one, or not slower, or faster)
    pub fn reached(&self, typed: &str) -> Option<f64> {
        let v = bpm_of(typed.trim_matches(|c| matches!(c, ' ' | '\t'..='\r')).as_bytes())?.f();
        ((v - self.from) * self.dir as f64 > 0.05).then_some(v * self.beat)
    }
    /// what's wrong with one that isn't
    pub fn problem(&self) -> String {
        format!("A {} ends {} than the tempo it starts from ({}): write the tempo it reaches, e.g. {}.", self.name(),
                if self.dir < 0 { "slower" } else { "faster" }, tempo_number(self.from), self.guess())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use score_host::{Cc, Clip};

    /// 4/4 at 120, a rit. from QN 8 to 90 at 12, back to 120 at 16; the start's beat set to a
    /// dotted quarter (its markers' "times" are quarter notes)
    struct Map;
    impl Host for Map {
        fn clip_get(&self, _: Clip, _: &str) -> Option<String> { None }
        fn clip_set(&self, _: Clip, _: &str, _: &str) -> bool { false }
        fn midi_hash(&self, _: Clip) -> Option<String> { None }
        fn ccs(&self, _: Clip) -> Vec<Cc> { Vec::new() }
        fn cc_insert(&self, _: Clip, _: &Cc) -> bool { false }
        fn cc_delete(&self, _: Clip, _: i32) -> bool { false }
        fn cc_set_shape(&self, _: Clip, _: i32, _: i32, _: f64) -> bool { false }
        fn cc_sort(&self, _: Clip) {}
        fn project_get(&self, _: &str, k: &str) -> Option<String> { (k == "tempo_beats").then(|| "0.000000:1.5000;".to_string()) }
        fn measure(&self, i: i32) -> Option<(f64, f64, i32, i32)> { Some((4.0 * i as f64, 4.0 * (i + 1) as f64, 4, 4)) }
        fn qn_measure(&self, q: f64) -> Option<(i32, f64, f64)> { let i = (q / 4.0).floor(); Some((i as i32 + 1, 4.0 * i, 4.0 * i + 4.0)) }
        fn tempo_markers(&self) -> Option<Vec<(f64, bool)>> { Some(vec![(8.0, true), (12.0, false), (16.0, false)]) }
        fn time_qn(&self, t: f64) -> Option<f64> { Some(t) }
        fn qn_time(&self, q: f64) -> Option<f64> { Some(0.5 * q.min(12.0) + (q - 12.0).clamp(0.0, 4.0) * 60.0 / 90.0 + 0.5 * (q - 16.0).max(0.0)) }
    }

    #[test]
    fn the_tempo_gone_back_to() {
        let at = |stop, q| a_tempo(&Map, stop, q).unwrap().map(|v| v.round());
        assert_eq!(at(Some(38400.0), 8.0), None, "no change before it");
        assert_eq!(at(Some(38400.0), 12.0), Some(120.0), "the tempo before the rit.");
        assert_eq!(at(Some(38400.0), 20.0), None, "gone back already");
        assert_eq!(at(None, 12.0), None, "no score yet");
    }

    #[test]
    fn the_beat_in_force() {
        assert_eq!(beat_at(&Map, Some(38400.0), 13.0), Ok(Num::F(1.5)), "the last marking's, set by hand");
        assert_eq!(beat_at(&Map, None, 13.0), Ok(Num::I(1)), "no score yet: the default");
    }

    #[test]
    fn a_bars_tempo_typed() {
        let t = |text| tempo_input(&Map, 2, text).unwrap();
        assert_eq!(t("q,90"), Some(Tempo { start: 8.0, qpm: Num::I(90), store: None }), "the beat 4/4 gives: not kept");
        assert_eq!(t("Q., 60"), Some(Tempo { start: 8.0, qpm: Num::F(90.0), store: Some(Num::F(1.5)) }));
        assert_eq!(t("w,60"), None);
        let d = tempo_dialog(&Map, Some(38400.0), 0).unwrap();
        assert_eq!((&d["title"], &d["facts"]["m"], &d["fields"][0][1], &d["fields"][1][1]), (&json!("Tempo at bar 1"), &json!(0), &json!("q."), &json!("80")), "120 quarters, in the dotted quarters set");
        assert_eq!(time_dialog(&Map, 4).unwrap()["fields"][0][1], json!("4/4"));
    }

    #[test]
    fn a_rits_tempo_typed() {
        let rit = Ramp::at(&Map, Some(38400.0), -1, 0.0).unwrap();             // (120 quarters, in the dotted quarters set: 80)
        let d = rit.dialog(0.0, 4.0);
        assert_eq!((&d["title"], &d["fields"][0]), (&json!("rit. from 80"), &json!(["Tempo it reaches (dotted quarter notes per minute)", "60", 60])));
        assert_eq!((rit.reached(" 60 "), rit.reached("80"), rit.reached("0.5"), rit.reached("6 0"), rit.reached("")), (Some(90.0), None, None, None, None));
        assert_eq!(rit.problem(), "A rit. ends slower than the tempo it starts from (80): write the tempo it reaches, e.g. 60.");
        let accel = Ramp::at(&Map, None, 1, 0.0).unwrap();
        assert_eq!((accel.dialog(0.0, 4.0)["title"].as_str(), accel.reached("150"), accel.reached("100")), (Some("accel. from 120"), Some(150.0), None));
        assert_eq!(tempo_number(66.666), "66.67");
    }

    #[test]
    fn items_and_their_acts() {
        let (text, acts) = crate::menus::shown(&bar_items(&Map, 2).unwrap());
        assert!(text.starts_with(">Time signature at bar 3|2/4|3/4|!4/4|") && text.contains("|12/8|Common time (C)|Cut time (alla breve)|<Other...|Tempo at bar 3...|>Key signature at bar 3|"), "{text}");
        for act in [json!({ "act": "time_signature", "m": 2, "num": 7, "den": 8 }), json!({ "act": "time_signature", "m": 2 }), json!({ "act": "tempo", "m": 2 }),
                    json!({ "act": "time_signature", "m": 2, "num": 2, "den": 2, "sym": "cut" }),
                    json!({ "act": "key", "m": 2, "fifths": -3 }), json!({ "act": "ottava", "dir": -1 })] { assert!(acts.contains(&act), "{act} in {acts:?}") }
    }

    #[test]
    fn reading_time() {
        assert_eq!(time_input(b" 7 / 8 "), Some((7, 8)));
        assert_eq!(time_input(b"07/08"), Some((7, 8)));
        assert_eq!(time_input(b"7/7"), None);
        assert_eq!(time_input(b"65/8"), None);
        assert_eq!(time_input(b"0/8"), None);
        assert_eq!(time_input(b"7/8x"), None);
        assert_eq!(time_input(b"7"), None);
        assert_eq!(time_input(b"99999999999999999999/4"), None);
        // (common and cut time)
        assert_eq!(time_typed(b" c "), Some((4, 4, Some(Sym::Common))));
        assert_eq!([time_typed(b"C|"), time_typed("¢".as_bytes())], [Some((2, 2, Some(Sym::Cut))); 2]);
        assert_eq!((time_typed(b"2/2"), time_typed(b"CC")), (Some((2, 2, None)), None));
    }

    #[test]
    fn reading_tempo() {
        assert_eq!(beat_and_number(b" Q. , 60 "), Some((Num::F(1.5), Num::I(60))));
        assert_eq!(beat_and_number(b"h,120."), Some((Num::I(2), Num::F(120.0))));
        assert_eq!(beat_and_number(b"q,0.5"), None);
        assert_eq!(beat_and_number(b"q,1.2.3"), None);
        assert_eq!(beat_and_number(b"q 60"), None);
        assert_eq!(beat_and_number(b"w,60"), None);
        assert_eq!(beat_and_number(b"q,,60"), None);
        assert_eq!(beat_and_number(b"q, 961"), None);
        assert_eq!(beat_name(0.75), "e.");
        assert_eq!(beat_name(1.25), "q");
        assert_eq!((beat_words(1.5), beat_words(1.25)), ("dotted quarter", "quarter"));
    }
}
