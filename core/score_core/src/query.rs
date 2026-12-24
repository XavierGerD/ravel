//! What the editor asks of a laid out score (hosts/reaper/scripts/ScoreEditor/score/query.lua's questions, asked
//! of the core): the notes (the layout's hits) and markings at a point,
//! in a box or a passage, a note's pieces, the selection shown again in place (L.reselect), the
//! hidden markings greyed out (R.flag_hidden). Answers are indices (0-based) into the layout's hits
//! and marks; the editor asks for the ones it hasn't seen (hit_value, mark_value), keeping one
//! table each per layout. Filters are query.lua's, as JSON.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};

use crate::layout::{Hit, Layout, MarkRec, Prim, Sel, K};
use crate::model::{event_value, EvRef, Staff};

/// a hit's note: (its id: take and index, selected, tied from the note before)
fn note_of<'a>(h: &Hit, staves: &'a [Staff]) -> Option<(Option<&'a crate::model::NoteId>, bool, bool)> {
    match &h.note {
        Sel::Note(si, r, k) => { let n = &staves[*si].ev(*r).notes[*k]; Some((n.id.as_ref(), n.sel == Some(true), n.tie_end)) }
        Sel::Grace(si, r, k) => { let g = &staves[*si].ev(*r).graces.as_ref()?[*k]; Some((g.id.as_ref(), g.sel == Some(true), false)) }
        _ => None,
    }
}

/// whether a hit's note is selected
pub fn is_selected(h: &Hit, staves: &[Staff]) -> bool { note_of(h, staves).is_some_and(|n| n.1) }
/// a hit's note's pitch
pub fn pitch_of(h: &Hit, staves: &[Staff]) -> Option<i64> {
    match &h.note {
        Sel::Note(si, r, k) => Some(staves[*si].ev(*r).notes[*k].pitch),
        Sel::Grace(si, r, k) => Some(staves[*si].ev(*r).graces.as_ref()?[*k].pitch),
        _ => None,
    }
}

/// where the layout put an event (its x, its top, its stem's tip and x), as the Lua engine's events
/// had it
fn stem_of(ev: &mut Value, e: &crate::model::Event) {
    if let Value::Object(m) = ev {
        for (k, v) in [("x", e.x), ("top", e.top), ("tip", e.tip), ("stem_x", e.stem_x)] {
            if let Some(v) = v { m.insert(k.into(), json!(v)); }
        }
        if e.chord { m.insert("hw".into(), json!(e.hw)); }
    }
}

/// a hit as query.lua describes one: its box, staff, event (ev_key: which, to keep one table per
/// event) and note
pub fn hit_value(lay: &Layout, staves: &[Staff], i: usize) -> Value {
    let h = &lay.hits[i];
    let (si, r) = h.ev;
    let mut ev = event_value(staves[si].ev(r));
    if let Value::Object(m) = &mut ev {
        m.remove("notes");
        // (its grace notes by their ids only: copied with it, copy_acts.rs)
        if let Some(Value::Array(gs)) = m.remove("graces") {
            let ids: Vec<Value> = gs.into_iter().filter_map(|g| g.get("id").cloned()).map(|id| json!({ "id": id })).collect();
            if !ids.is_empty() { m.insert("graces".into(), Value::Array(ids)); }
        }
    }
    stem_of(&mut ev, staves[si].ev(r));
    let note = match &h.note {
        Sel::Note(s, er, k) => crate::model::note_value(&staves[*s].ev(*er).notes[*k]),
        Sel::Grace(s, er, k) => {
            let g = &staves[*s].ev(*er).graces.as_ref().unwrap()[*k];
            let mut m = Map::new();
            for (n, v) in [("pitch", g.pitch), ("step", g.step), ("alter", g.alter), ("octave", g.octave), ("pos", g.pos), ("dn", g.dn)] { m.insert(n.into(), json!(v)); }
            if let Some(id) = &g.id { m.insert("id".into(), json!({ "take": &*id.take, "index": id.index })); }
            if let Some(s) = g.sel { m.insert("sel".into(), json!(s)); }
            m.insert("grace".into(), json!(true));
            Value::Object(m)
        }
        _ => Value::Null,
    };
    json!({ "i": i + 1, "x1": h.x1, "y1": h.y1, "x2": h.x2, "y2": h.y2, "staff": h.staff, "ev": ev,
            "ev_key": format!("{}:{}:{}", si, r.mi, r.ei), "note": note })
}

/// a marking as query.lua describes one (its event, if any, by ev_key too)
pub fn mark_value(lay: &Layout, staves: &[Staff], i: usize) -> Value {
    let k = &lay.marks[i];
    let mut mm = Map::new();
    mm.insert("i".into(), json!(i + 1));
    for (n, v) in [("x1", k.x1), ("y1", k.y1), ("x2", k.x2), ("y2", k.y2)] { mm.insert(n.into(), json!(v)); }
    mm.insert("kind".into(), json!(k.kind));
    if let Some(v) = k.staff { mm.insert("staff".into(), json!(v)); }
    for (n, v) in [("tick", k.tick), ("t2", k.t2), ("q1", k.q1), ("q2", k.q2), ("hx", k.hx), ("hy", k.hy)] {
        if let Some(v) = v { mm.insert(n.into(), json!(v)); }
    }
    if let Some(v) = &k.label { mm.insert("label".into(), json!(v)); }
    if let Some(v) = &k.name { mm.insert("name".into(), json!(v)); }
    if let Some(v) = k.bar { mm.insert("bar".into(), json!(v)); }
    if let Some(v) = k.bar_end { mm.insert("bar_end".into(), json!(v)); }
    if let Some(v) = k.voice { mm.insert("voice".into(), json!(v)); }
    if let Some(v) = &k.ccs { mm.insert("ccs".into(), json!(v)); }
    if let Some((si, r)) = k.ev {
        let mut ev = event_value(staves[si].ev(r));
        if let Value::Object(m) = &mut ev { m.remove("graces"); }
        stem_of(&mut ev, staves[si].ev(r));
        mm.insert("ev".into(), ev);
        mm.insert("ev_key".into(), json!(format!("{}:{}:{}", si, r.mi, r.ei)));
    }
    if let Some(v) = &k.anchors { mm.insert("anchors".into(), json!(v)); }
    if let Some(v) = &k.bm { mm.insert("bm".into(), json!(v)); }
    if let Some(v) = &k.hit { mm.insert("hit".into(), json!(v)); }
    if let Some(c) = &k.curve {
        let mut cm = Map::new();
        cm.insert("pts".into(), json!(c.pts));
        cm.insert("base".into(), json!(c.base));
        if let Some(o) = &c.off { cm.insert("off".into(), json!(o)); }
        if let Some(f) = &c.fold { cm.insert("fold".into(), crate::layout::slur_fold_value(f)); }
        mm.insert("curve".into(), Value::Object(cm));
    }
    Value::Object(mm)
}

fn num(f: &Value, k: &str) -> Option<f64> { f.get(k).and_then(Value::as_f64) }
fn flag(f: &Value, k: &str) -> bool { f.get(k).map_or(false, |v| !v.is_null() && v != &Value::Bool(false)) }
fn box_of(f: &Value, k: &str) -> Option<[f64; 4]> {
    let b = f.get(k)?;
    Some([num(b, "x1")?, num(b, "y1")?, num(b, "x2")?, num(b, "y2")?])
}
/// a set given as { [name] = true } or a list of names
fn set_of(f: &Value, k: &str) -> Option<HashSet<String>> {
    match f.get(k)? {
        Value::Object(m) => Some(m.iter().filter(|(_, v)| v.as_bool() != Some(false)).map(|(k, _)| k.clone()).collect()),
        Value::Array(a) => Some(a.iter().filter_map(|v| v.as_str().map(String::from)).collect()),
        _ => None,
    }
}

/// the clickable note under (x, y) (the nearest middle up and down where noteheads overlap)
pub fn note_at(lay: &Layout, staves: &[Staff], x: f64, y: f64) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, h) in lay.hits.iter().enumerate() {
        if x >= h.x1 && x <= h.x2 && y >= h.y1 && y <= h.y2 && note_of(h, staves).map_or(false, |n| n.0.is_some()) {
            let d = (y - (h.y1 + h.y2) / 2.0).abs();
            if best.map_or(true, |(_, bd)| d < bd) { best = Some((i, d)) }
        }
    }
    best.map(|b| b.0)
}

/// where the notes shown selected are: each one's tick (a tied note's: each piece's shown so)
pub fn selected_ticks(lay: &Layout, staves: &[Staff]) -> Vec<f64> {
    lay.hits.iter().filter(|h| note_of(h, staves).map_or(false, |(id, sel, _)| id.is_some() && sel))
        .map(|h| staves[h.ev.0].ev(h.ev.1).tick as f64).collect()
}

/// a note's hits (a tied note's pieces), in time order
pub fn pieces(lay: &Layout, staves: &[Staff], take: &str, index: i64) -> Vec<usize> {
    let mut out: Vec<usize> = (0..lay.hits.len())
        .filter(|&i| note_of(&lay.hits[i], staves).and_then(|n| n.0).map_or(false, |id| &*id.take == take && id.index == index))
        .collect();
    out.sort_by_key(|&i| { let (si, r) = lay.hits[i].ev; staves[si].ev(r).tick });
    out
}

/// the hits that fit f (Q.notes's filter), in layout order
pub fn notes(lay: &Layout, staves: &[Staff], f: &Value) -> Vec<usize> {
    let (ids, starts, t2_in) = (flag(f, "ids"), flag(f, "starts"), flag(f, "t2_in"));
    let (staff, s1, s2, shown, voice, tick) = (num(f, "staff"), num(f, "s1"), num(f, "s2"), num(f, "shown"), num(f, "voice"), num(f, "tick"));
    let (t1, t2) = (num(f, "t1"), num(f, "t2"));
    let bx = box_of(f, "box");
    (0..lay.hits.len()).filter(|&i| {
        let h = &lay.hits[i];
        let Some((id, _, tie_end)) = note_of(h, staves) else { return false };
        let ev = staves[h.ev.0].ev(h.ev.1);
        let t = ev.tick as f64;
        let st = h.staff as f64;
        (!ids || id.is_some()) && !(starts && tie_end)
            && staff.map_or(true, |s| st == s) && s1.map_or(true, |a| st >= a && st <= s2.unwrap_or(f64::INFINITY))
            && shown.map_or(true, |s| st + ev.cross.unwrap_or(0) as f64 == s) && voice.map_or(true, |v| ev.voice.unwrap_or(1) as f64 == v)
            && tick.map_or(true, |k| t == k)
            && t1.map_or(true, |a| t >= a && (t2.map_or(true, |b| t < b || (t2_in && t == b))))
            && bx.map_or(true, |b| h.x2 >= b[0] && h.x1 <= b[2] && h.y2 >= b[1] && h.y1 <= b[3])
    }).collect()
}

/// the first notehead of a chord: on this staff, at this tick, of this voice
pub fn first_note(lay: &Layout, staves: &[Staff], staff: usize, tick: Option<f64>, voice: i64) -> Option<usize> {
    lay.hits.iter().position(|h| h.staff == staff && {
        let ev = staves[h.ev.0].ev(h.ev.1);
        tick.is_none_or(|t| ev.tick as f64 == t) && ev.voice.unwrap_or(1) == voice && note_of(h, staves).is_some()
    })
}

/// whether hit i's notehead is tied to the next of its note
pub fn ties(lay: &Layout, staves: &[Staff], i: usize) -> bool {
    matches!(lay.hits.get(i).map(|h| &h.note), Some(Sel::Note(si, r, k)) if staves[*si].ev(*r).notes[*k].tie_start)
}

/// hit i's note's id (take and index)
pub fn note_id<'a>(lay: &Layout, staves: &'a [Staff], i: usize) -> Option<&'a crate::model::NoteId> { note_of(lay.hits.get(i)?, staves)?.0 }

/// whether the selected notes are just those starting in staves s1 to s2, ticks t1 to t2
pub fn selection_is(lay: &Layout, staves: &[Staff], s1: f64, s2: f64, t1: f64, t2: f64) -> bool {
    lay.hits.iter().all(|h| {
        let Some((id, sel, tie_end)) = note_of(h, staves) else { return true };
        if id.is_none() || tie_end { return true }
        let t = staves[h.ev.0].ev(h.ev.1).tick as f64;
        let inside = (h.staff as f64) >= s1 && (h.staff as f64) <= s2 && t >= t1 && t < t2;
        sel == inside
    })
}

pub(crate) fn bezier(q: &[f64], t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (a * q[0] + b * q[2] + c * q[4] + d * q[6], a * q[1] + b * q[3] + c * q[5] + d * q[7])
}
fn curve_distance(pts: &[f64], x: f64, y: f64) -> f64 {
    (0..=48).map(|i| { let (cx, cy) = bezier(pts, i as f64 / 48.0); ((x - cx).powf(2.0) + (y - cy).powf(2.0)).sqrt() }).fold(f64::INFINITY, f64::min)
}

/// the marking under (x, y): the smallest there; a slur only near its curve
pub fn mark_at(lay: &Layout, x: f64, y: f64) -> Option<usize> { mark_at_of(lay, x, y, |_| true) }
/// ...of those `of` has
pub fn mark_at_of(lay: &Layout, x: f64, y: f64, of: impl Fn(&MarkRec) -> bool) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, m) in lay.marks.iter().enumerate().filter(|(_, m)| of(m)) {
        if x >= m.x1 && x <= m.x2 && y >= m.y1 && y <= m.y2 {
            let a = match (&m.curve, &m.hit) {
                (Some(c), _) => if curve_distance(&c.pts, x, y) <= 0.7 { Some(0.5) } else { None },
                (_, Some(h)) => {                               // (a beam: only near its line)
                    let (dx, dy) = (h[2] - h[0], h[3] - h[1]);
                    let t = (((x - h[0]) * dx + (y - h[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                    if ((x - h[0] - t * dx).powi(2) + (y - h[1] - t * dy).powi(2)).sqrt() <= h[4] { Some(0.6) } else { None }
                }
                _ => Some((m.x2 - m.x1) * (m.y2 - m.y1)),
            };
            if let Some(a) = a { if best.map_or(true, |(_, ba)| a < ba) { best = Some((i, a)) } }
        }
    }
    best.map(|b| b.0)
}

/// the markings that fit f (Q.marks's filter), in layout order
pub fn marks(lay: &Layout, f: &Value) -> Vec<usize> {
    let (kinds, skip) = (set_of(f, "kinds"), set_of(f, "skip"));
    let (staff, s1, s2, t1, t2) = (num(f, "staff"), num(f, "s1"), num(f, "s2"), num(f, "t1"), num(f, "t2"));
    let c = box_of(f, "centre");
    let mt = f.get("match").filter(|v| v.is_object());
    (0..lay.marks.len()).filter(|&i| {
        let m = &lay.marks[i];
        let tick = m.tick.unwrap_or(-1.0);
        let st = m.staff.map(|s| s as f64);
        kinds.as_ref().map_or(true, |k| k.contains(m.kind)) && !skip.as_ref().map_or(false, |k| k.contains(m.kind))
            && staff.map_or(true, |s| st == Some(s))
            && s1.map_or(true, |a| st.map_or(true, |s| s >= a && s <= s2.unwrap_or(f64::INFINITY)))
            && t1.map_or(true, |a| tick >= a && tick < t2.unwrap_or(f64::INFINITY))
            && c.map_or(true, |b| { let (cx, cy) = ((m.x1 + m.x2) / 2.0, (m.y1 + m.y2) / 2.0); cx >= b[0] && cx <= b[2] && cy >= b[1] && cy <= b[3] })
            && mt.map_or(true, |w| {
                w.get("kind").and_then(Value::as_str) == Some(m.kind) && num(w, "staff") == st && num(w, "tick") == m.tick
                    && w.get("label").and_then(Value::as_str) == m.label.as_deref()
            })
    }).collect()
}

/// The selection shown again without laying out again (L.reselect): picked, the selected notes
/// by (take, index); piece: a tied note's one piece selected on its own, (take, index, tick). The
/// notes' selection set in the staves, the prims that follow it recoloured; how many changed.
pub fn reselect(lay: &mut Layout, staves: &mut [Staff], picked: &HashSet<(String, i64)>, piece: Option<(String, i64, i64)>) -> usize {
    let mut changed_evs: HashSet<(usize, EvRef)> = HashSet::new();
    let mut notes_set: HashMap<Sel, bool> = HashMap::new();
    for h in &lay.hits {
        let (si, r) = h.ev;
        let ev_tick = staves[si].ev(r).tick;
        let ev_dur = staves[si].ev(r).dur;
        let (id, cur) = match &h.note {
            Sel::Note(s, er, k) => { let n = &staves[*s].ev(*er).notes[*k]; (n.id.clone(), n.sel == Some(true)) }
            Sel::Grace(s, er, k) => { let g = &staves[*s].ev(*er).graces.as_ref().unwrap()[*k]; (g.id.clone(), g.sel == Some(true)) }
            _ => continue,
        };
        let Some(id) = id else { continue };
        let mut v = picked.contains(&(id.take.to_string(), id.index));
        if v {
            if let Some((t, i, tick)) = &piece {
                if &*id.take == t && id.index == *i { v = *tick >= ev_tick && *tick < ev_tick + ev_dur }
            }
        }
        if cur != v {
            match &h.note {
                Sel::Note(s, er, k) => staves[*s].ev_mut(*er).notes[*k].sel = Some(v),
                Sel::Grace(s, er, k) => staves[*s].ev_mut(*er).graces.as_mut().unwrap()[*k].sel = Some(v),
                _ => {}
            }
            notes_set.insert(h.note.clone(), v);
            changed_evs.insert((si, r));
        }
    }
    if notes_set.is_empty() { return 0 }
    let chord = |staves: &[Staff], si: usize, r: EvRef| staves[si].ev(r).notes.iter().any(|n| n.sel == Some(true));
    let mut n = 0;
    let mut set = |p: &mut Prim, v: bool| { if (p.sel == Some(true)) != v { p.sel = Some(v); n += 1 } };
    for p in lay.prims.iter_mut() {
        match &p.sel_ref {
            Sel::None => {}
            s @ (Sel::Note(..) | Sel::Grace(..)) => { if let Some(&v) = notes_set.get(s) { set(p, v) } }
            Sel::Chord(si, r) => { if changed_evs.contains(&(*si, *r)) { let v = chord(staves, *si, *r); set(p, v) } }
            Sel::Beam(si, group) => {
                if group.iter().any(|r| changed_evs.contains(&(*si, *r))) {
                    let v = group.iter().any(|r| chord(staves, *si, *r));
                    set(p, v)
                }
            }
        }
    }
    n
}

/// R.flag_hidden's kinds of prims each kind of marking is drawn with
fn mark_prims(kind: &str, k: K) -> bool {
    use K::*;
    match kind {
        "slur" => k == Slur,
        "dyn" => k == Dyn,
        "text" => k == Text,
        "legato" => matches!(k, Text | Line),
        "pin" => k == Line,
        "pedal" => matches!(k, Glyph | Line | Rect),
        "artic" => matches!(k, Glyph | Rect | Poly),
        "tempo" => matches!(k, Metro | Text | Glyph | Line),
        "clef" | "rest" => k == Glyph,
        "orn" => matches!(k, Glyph | Line | Rect),
        _ => false,
    }
}

/// which of a prim's flags flag_marks sets
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Flag { Hidden, Skip, Diff }

/// The prims of the markings `which` picks (R.flag_hidden's, R.skip_mark's: those of its kinds
/// anchored in its box) flagged: hidden (greyed out), skip (left out) or diff (their MIDI differs).
pub fn flag_marks(lay: &mut Layout, which: &dyn Fn(usize, &MarkRec) -> bool, flag: Flag) {
    let set = |p: &mut Prim, v: bool| match flag { Flag::Hidden => p.hidden = v, Flag::Skip => p.skip = v, Flag::Diff => p.mdiff = v };
    let boxes: Vec<MarkRec> = lay.marks.iter().enumerate().filter(|(i, m)| which(*i, m)).map(|(_, m)| m.clone()).collect();
    for p in lay.prims.iter_mut() { set(p, false) }
    if boxes.is_empty() { return }
    for p in lay.prims.iter_mut() {
        let (x, _, y1, y2) = crate::render::extent_of(p);
        let y = if matches!(p.k, K::Text | K::Dyn | K::Metro) { p.y - 0.5 } else { (y1 + y2) / 2.0 };
        for m in &boxes {
            if mark_prims(m.kind, p.k) && x >= m.x1 - 0.3 && x <= m.x2 + 0.3 && y >= m.y1 - 0.6 && y <= m.y2 + 0.6 {
                set(p, true);
                break;
            }
        }
    }
}

/// How near (ticks) a notation lane's event is to the marking it makes: the editor puts a note's
/// switches a tick before it.
const LANE_NEAR: f64 = 8.0;

/// Whether a marking is one a notation lane's event at `tick` makes (cc: the lane, its
/// encoding; `dyn_cc`: whether it is the dynamics lane): of the kinds that lane is drawn as, where
/// the marking starts or ends.
pub fn lane_mark(m: &MarkRec, cc: i64, dyn_cc: bool, tick: f64) -> bool {
    use crate::codes;
    let kind = if dyn_cc { matches!(m.kind, "dyn" | "pin") } else {
        let by_kind = match cc {
            codes::CC_LENGTH | codes::CC_TENUTO | codes::CC_ACCENT | codes::CC_TREMOLO => m.kind == "artic",
            codes::CC_LEGATO => matches!(m.kind, "slur" | "legato"),
            codes::CC_PEDAL => m.kind == "pedal",
            _ => false,
        };
        by_kind || (m.kind == "text" && m.ccs.as_ref().is_some_and(|c| c.contains(&cc)))
    };
    let near = |t: Option<f64>| t.is_some_and(|t| (t - tick).abs() <= LANE_NEAR);
    kind && (near(m.tick) || near(m.t2))
}

/// a marking's key as the project keeps hidden ones (S.mark_key): kind, label, tick, its staff's
/// track's GUID and grand part
pub fn mark_key(m: &MarkRec, staff_id: &dyn Fn(usize) -> Option<String>) -> String {
    let label = m.label.as_deref().or(m.name.as_deref()).unwrap_or("");
    let tick = (m.tick.unwrap_or(0.0) + 0.5).floor() as i64;
    let staff = m.staff.and_then(|s| staff_id(s - 1)).unwrap_or_default();
    format!("{}|{}|{}|{}", m.kind, label, tick, staff)
}

/// A click (x, y, layout units) in staff si's (0-based) dynamics row: under it, clear of the bar a
/// click on the staff selects; above it too when voice 2 has dynamics of its own (voice 1's are then
/// drawn there). Where a dynamic, or a hairpin's end, goes there: of the bar's beats (its time
/// signature's unit, a quarter at most: a 6/8 bar's eighths), its end and the staff's chords in it,
/// the one drawn nearest x. (tick, voice: 1 or 2, the row's baseline y); None: not in a dynamics row.
pub fn dyn_spot(lay: &Layout, staves: &[Staff], x: f64, y: f64, si: usize) -> Option<(i64, i64, f64)> {
    let (top, st) = (lay.staves.get(si)?.top, staves.get(si)?);
    let below = y > top + 5.0 && y <= top + 4.0 + st.dyn_row + 2.0;
    let above = st.dynamics2.is_some() && y < top - 1.0 && y >= top - st.dyn_up_row - 2.5;
    if !(below || above) { return None }
    let voice = if below && st.dynamics2.is_some() { 2 } else { 1 };
    let row = if below { top + 4.0 + st.dyn_row } else { top - st.dyn_up_row };
    let t0 = crate::layout::tick_at(&lay.timemap, x);
    let mi = lay.mticks.iter().rposition(|m| m.0 as f64 <= t0 + 0.5).unwrap_or(0);
    let &(start, len) = lay.mticks.get(mi)?;
    let tpq = crate::theory::TPQ;
    let beat = (4 * tpq / lay.measures.get(mi).map_or(4, |m| m.den).max(1)).clamp(1, tpq);
    let mut ticks: Vec<i64> = (0..).map(|k| start + k * beat).take_while(|&t| t < start + len).collect();
    ticks.push(start + len);
    for ev in st.measures.get(mi).map_or(&[][..], |m| m.events.as_slice()) {
        if ev.chord && ev.tick >= start && ev.tick < start + len { ticks.push(ev.tick) }
    }
    let off = |t: i64| (crate::layout::x_at(&lay.timemap, t as f64) - x).abs();
    ticks.into_iter().min_by(|a, b| off(*a).total_cmp(&off(*b)).then(a.cmp(b))).map(|t| (t, voice, row))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lane_events_marking() {
        let m = |kind: &'static str, tick: f64, t2: Option<f64>, ccs: Option<Vec<i64>>| MarkRec { kind, tick: Some(tick), t2, ccs, ..Default::default() };
        // a staccato's CC15 a tick before its note: the articulation there, not a slur
        assert!(lane_mark(&m("artic", 960.0, None, None), 15, false, 959.0));
        assert!(!lane_mark(&m("slur", 960.0, None, None), 15, false, 959.0));
        // a slur's end (CC19 back to 0): matched by where it ends
        assert!(lane_mark(&m("slur", 0.0, Some(1440.0), None), 19, false, 1439.0));
        // the dynamics lane: dynamics and hairpins
        assert!(lane_mark(&m("dyn", 0.0, None, None), 11, true, 0.0) && lane_mark(&m("pin", 0.0, Some(960.0), None), 1, true, 960.0));
        // a technique's text: by the lanes it was read from
        assert!(lane_mark(&m("text", 0.0, None, Some(vec![18])), 18, false, -1.0));
        assert!(!lane_mark(&m("text", 0.0, None, Some(vec![16])), 18, false, -1.0));
        // too far
        assert!(!lane_mark(&m("artic", 960.0, None, None), 15, false, 900.0));
    }
}
