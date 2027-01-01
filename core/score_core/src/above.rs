//! What the window shows each frame over the score's lines (was Score
//! Editor.lua's draw_frame, PV.notices, PV.said_draw, PV.dialog_draw, PV.setup_draw, PV.radial_draw,
//! PV.palette_frame, PV.ribbon_draw and what PV.nv_notices recorded of them): what goes over the lines
//! (over.rs), then, over the pages: the note palette, the scrollbars (scrollbars.rs), the notices and recording rubato's banners, the
//! radial note menu, Instrument Setup and MIDI Setup, a message or a question, the dialog open, what follows
//! the mouse in a drag, the ribbon toolbar. Each is laid out where it was (palette.rs, dialogs.rs,
//! radial.rs, setup_view.rs, view_dialog.rs, ribbon.rs); here which are shown, in their order, recorded as
//! the native view takes them, which covers the window; the toasts over them all. Where the banner's buttons
//! (and the toasts) are is kept for the mouse (`Editor::banner`).

use score_host::Host;
use serde_json::{json, Value};

use crate::dialogs;
use crate::editor::{Editor, Window};
use crate::layout::Layout;
use crate::model::Staff;
use crate::over;
use crate::pages::Pages;
use crate::paint::paint;
use crate::render::{Fonts, Rec};
use crate::scrollbars;
use crate::setup_view::Cell;

/// what the core worked out for the window before (from the whole editor): Instrument Setup's and MIDI Setup's
/// rows when they're open (setup_acts.rs), the ribbon's state (ribbon_view.rs's frame, its items' put in)
#[derive(Default)]
pub struct Given { pub tables: Vec<(&'static str, Value)>, pub ribbon: Value }

/// the native view's overlay, whole (op: over.rs's; native: the view shows the pages; updated: a newer
/// version installed): { text, toolbar: the ribbon's height }. how = "lines", the tests': over.rs's answer
#[allow(clippy::too_many_arguments)]
pub fn run(op: &Value, ed: &mut Editor, h: &dyn Host, lay: &Layout, staves: &[Staff], pages: Option<&Pages>, fonts: &dyn Fonts,
           given: Given) -> Result<Value, String> {
    if op["how"] == "lines" { return over::run(op, ed, h, lay, staves, pages, fonts) }
    let native = op["native"] == true;
    let mut lines = if native { over::run(op, ed, h, lay, staves, pages, fonts)? } else { json!({}) };
    let mut text: String = lines["lines"].as_array().into_iter().flatten().filter_map(|l| l["text"].as_str()).collect();
    text.push_str("W\n");
    let win = Window::of(&op["view"], pages)?;
    let shapes = shapes(op, ed, lay, win.as_ref(), &mut lines, fonts, given.tables)?;
    let v = &op["view"];
    let mut rec = Rec::pixels();
    if !native { paint(&mut rec, &[json!(["rect", 0, 0, v["w"], v["h"], [1, 1, 1]])])? }   // (no pages: the message's paper)
    text.push_str(&std::mem::take(&mut rec.out));
    if v["layout"] == true && ed.palette {
        let picked = crate::palette::picked_dots(ed, lay, staves);
        text.push_str(ed.draw_palette(op, fonts, picked)?)
    }
    let mut rec = Rec::pixels();
    paint(&mut rec, &shapes)?;
    text.push_str(&rec.out);
    text.push_str(ed.draw_ribbon(&given.ribbon, fonts)?);
    // (a video being exported: over everything, the ribbon too; nothing under it can be pressed)
    let at = json!({ "scale": v["ui"], "w": v["w"], "h": v["h"], "mouse": { "x": op["mx"], "y": op["my"] } });
    if let Some(r) = ed.video_modal(&at, fonts) {
        let mut rec = Rec::pixels();
        paint(&mut rec, r["draw"].as_array().map_or(&[][..], |a| a))?;
        text.push_str(&rec.out);
        ed.banner = r["buttons"].as_array().into_iter().flatten().filter_map(|b| Some((b["id"].as_str()?.to_string(), Cell::of(b)?))).collect();
    }
    Ok(json!({ "text": text, "toolbar": ed.ribbon.h }))
}

/// everything over the view, in its order, as shapes at the window's pixels (over: over.rs's answer: note
/// input's hint, what follows the mouse in a drag)
fn shapes(op: &Value, ed: &mut Editor, lay: &Layout, win: Option<&Window>, over: &mut Value, fonts: &dyn Fonts, tables: Vec<(&'static str, Value)>)
          -> Result<Vec<Value>, String> {
    let v = op.get("view").ok_or("above: no view")?;
    let n = |k: &str| v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite()).ok_or_else(|| format!("above: the view has no {k}"));
    let shown = v.get("layout").and_then(Value::as_bool) == Some(true);
    let ui = n("ui")?;
    let mouse = json!({ "x": op["mx"], "y": op["my"] });
    // (under the toolbar, past the palette)
    let place = json!({ "scale": ui, "x": n("gutter")?, "y": n("toolbar")?, "w": n("w")?, "h": n("h")?, "mouse": mouse });
    let at = |more: Value| { let mut p = place.clone(); if let (Some(p), Value::Object(m)) = (p.as_object_mut(), more) { p.extend(m) } p };
    let (mut out, mut buttons) = (Vec::new(), Vec::new());
    let mut take = |mut r: Value| {
        if let Value::Array(a) = r["draw"].take() { out.extend(a) }
        for b in r["buttons"].as_array().into_iter().flatten() {
            if let (Some(id), Some(c)) = (b["id"].as_str(), Cell::of(b)) { buttons.push((id.to_string(), c)) }
        }
    };
    // (under the rest; the zoom beside them)
    let (right, bottom) = win.map_or((0.0, 0.0), |w| scrollbars::edges(ed, w));
    if let Some(w) = win { take(json!({ "draw": scrollbars::draw(ed, w) })) }
    let banner = ed.rubato_banner(Some(lay));
    // (the message or question shown: a card, a popup when it has a title)
    let said = ed.said.as_ref().filter(|_| ed.recording.is_none() && ed.rubato_result.is_none()).map(|s| {
        let mut c = json!({ "text": s.text, "buttons": s.buttons() });
        if let Some(t) = &s.title { c["title"] = json!(t) }
        c
    });
    // (what needs no answer: toasts; the font missing and a newer version installed said once)
    if shown && !fonts.has("Leland") && !ed.font_told { ed.font_told = true; ed.say("The Leland music font was not found.") }
    if op["updated"] == true && !ed.updated_seen { ed.updated_seen = true; ed.toast(dialogs::UPDATED) }
    // (recording rubato's and the one said, one over another in the middle of the score's room; with a table
    // open, it over them on its own, and theirs under it not to be pressed)
    let open = !tables.is_empty();
    let spec = at(json!({
        "hint": over["hint"], "banner": banner, "said": if open { None } else { said.clone() },
        "gutter": shown, "zoom": ed.sp / ui, "right": right, "bottom": bottom,
    }));
    let room = dialogs::room(&spec);
    let mut notices = dialogs::notices(&spec, fonts);
    let said = match said {
        Some(mut c) if open => {
            if let (Value::Object(c), Value::Object(r)) = (&mut c, &room) { c.extend(r.clone()) }
            Some(dialogs::popup(&c, fonts))
        }
        _ => Some(notices["said"].take()).filter(Value::is_object),
    };
    if open { notices["buttons"] = json!([]) }
    take(notices);
    if ed.radial.is_some() { take(json!({ "draw": ed.draw_radial(fonts) })) }
    for (which, t) in &tables {
        take(match *which { "export" => ed.draw_export(t, fonts)?, "shortcuts" => ed.draw_shortcuts(t, fonts)?, "settings" => ed.draw_settings(t, fonts)?, _ => ed.draw_setup(which, t, fonts)? })
    }
    // (over them: a message can be said while one is open)
    if let Some(r) = said { take(r) }
    if ed.dialog.is_some() { take(ed.draw_dialog(&room, fonts)) }
    // (the toasts at the top of the score's room, over all of it: pressed first)
    let list: Vec<(u64, &str)> = ed.toasts.iter().map(|t| (t.id, t.text.as_str())).collect();
    if !list.is_empty() { take(dialogs::toasts(&room, &list, fonts)) }
    take(json!({ "draw": over["drag"].take() }));
    ed.banner = buttons;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::MockFonts;
    use crate::over::tests::Project;

    const NONE: Project = Project { breaks: "", edit: 0.0, play: None };

    fn ask(ed: &mut Editor, more: Value) -> String {
        let mut op = json!({ "mx": 300, "my": 200, "view": { "layout": false, "w": 900, "h": 600, "gutter": 80, "toolbar": 94, "ui": 1 } });
        op.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let given = Given { tables: vec![], ribbon: crate::ribbon_view::frame(&op, &MockFonts) };
        let r = run(&op, ed, &NONE, &Layout::default(), &[], None, &MockFonts, given).unwrap();
        assert_eq!(r["toolbar"], 94.0);
        r["text"].as_str().unwrap().to_string()
    }
    /// the texts drawn at the size of what goes over the score, in their order
    fn texts(t: &str) -> Vec<String> {
        let of = |l: &str| {
            let w: Vec<&str> = l.split(' ').collect();
            let b: Vec<u8> = (0..w[7].len() / 2).map(|i| u8::from_str_radix(&w[7][2 * i..2 * i + 2], 16).unwrap()).collect();
            String::from_utf8(b).unwrap()
        };
        t.lines().filter(|l| l.starts_with("T Arial ")).map(of).collect()
    }
    /// ...up to the ribbon's
    fn over(t: &str) -> Vec<String> { texts(t.split("K 0.000 0.000 900.000 94.000\n").next().unwrap()) }

    #[test]
    fn what_is_shown_and_where_its_buttons_are() {
        let mut e = Editor::default();
        e.sp = 9.0;
        e.set_message(Some("No score."));
        e.say("Copied.");
        let t = ask(&mut e, json!({}));
        assert_eq!(over(&t), ["Zoom: 9.00", "No score.", "Copied."], "toasts, no OK, over the rest");
        let ids = |e: &Editor| e.banner.iter().map(|b| b.0.as_str()).collect::<Vec<_>>().join(" ");
        let (no_score, copied) = (e.toasts[0].id, e.toasts[1].id);
        assert_eq!(ids(&e), format!("toast_{no_score} toast_{copied}"));
        // (at the top of the window, no score shown: in the middle across 0 to 900, under the toolbar's 94, one
        // under another)
        let (a, b) = (&e.banner[0].1, &e.banner[1].1);
        assert!(a.y == 104.0 && b.y > a.y + a.h && b.y < a.y + a.h + 10.0, "{:?}", e.banner);
        assert!(e.banner.iter().all(|(_, c)| (c.x + c.w / 2.0 - 450.0).abs() <= 1.0), "{:?}", e.banner);
        // a question in the middle, the toasts kept; a newer version installed: said once
        e.ask("Replace it?", "Replace", None);
        let t = over(&ask(&mut e, json!({ "updated": true })));
        assert_eq!(t.join(" "), format!("Zoom: 9.00 Replace it? Replace (Enter) Cancel (Esc) No score. Copied. {}", dialogs::UPDATED));
        assert!(ids(&e).starts_with("said_yes said_no toast_"), "the toasts over it, pressed first: {}", ids(&e));
        e.answer(false);
        let n = e.toasts.len();
        ask(&mut e, json!({ "updated": true }));
        assert_eq!(e.toasts.len(), n, "said once");
        // clicked (mouse_acts.rs's): gone; the same message again: none, another: a toast
        for id in e.toasts.iter().map(|t| t.id).collect::<Vec<_>>() { e.dismiss_toast(id) }
        assert_eq!(over(&ask(&mut e, json!({ "updated": true }))), ["Zoom: 9.00"]);
        assert!(e.banner.is_empty());
        e.set_message(Some("No score."));
        assert_eq!(over(&ask(&mut e, json!({}))), ["Zoom: 9.00"]);
        e.set_message(Some("Error: x"));
        assert_eq!(over(&ask(&mut e, json!({}))), ["Zoom: 9.00", "Error: x"]);
        // past the gutter when the score shows
        let v = e.version;
        ask(&mut e, json!({ "native": false, "view": { "layout": true, "w": 900, "h": 600, "gutter": 80, "toolbar": 94, "ui": 1 } }));
        let c = &e.banner.last().unwrap().1;
        assert!((c.x + c.w / 2.0 - 490.0).abs() <= 1.0 && e.version == v, "{c:?}");
    }

    #[test]
    fn the_dialog_in_the_middle() {
        let mut e = Editor::default();
        e.open_dialog("Tempo", vec![("BPM".into(), "120".into(), 0.0)], false, None);
        ask(&mut e, json!({ "view": { "layout": true, "w": 900, "h": 600, "gutter": 80, "toolbar": 94, "ui": 1 } }));
        let hits = &e.dialog.as_ref().unwrap().hits;
        let (ok, field) = (hits.iter().find(|h| h.id == "ok").unwrap(), hits.iter().find(|h| h.id == "field").unwrap());
        // (past the gutter, 80, under the toolbar, 94)
        assert!(field.x > 80.0 + 200.0 && ok.x + ok.w < 900.0 - 200.0 && ok.y > 94.0 + 150.0 && field.y + field.h < 600.0 - 150.0, "{hits:?}");
    }

    #[test]
    fn a_popup_in_the_middle() {
        let mut e = Editor::default();
        e.sp = 9.0;
        e.ask_popup("Update available", "Ravel 0.2.0 is out. You have 0.1.1.", "Download", None);
        assert_eq!(over(&ask(&mut e, json!({}))), ["Zoom: 9.00", "Update available", "Ravel 0.2.0 is out. You have 0.1.1.", "Download (Enter)", "Cancel (Esc)"]);
        assert_eq!(e.banner.iter().map(|b| b.0.as_str()).collect::<Vec<_>>(), ["said_yes", "said_no"], "answered as the banner is");
        // (the room: past the gutter, 80, and under the toolbar, 94, to the window's 900 x 600, less the scrollbars')
        let (yes, no) = (&e.banner[0].1, &e.banner[1].1);
        assert!(yes.x > 80.0 + 200.0 && no.x + no.w < 900.0 - 200.0, "in the middle, not under the toolbar's left: {} to {}", yes.x, no.x + no.w);
        assert!(yes.y > (94.0 + 600.0) / 2.0 && yes.y < 600.0 - 150.0, "its buttons at its foot, under the middle: {}", yes.y);
        assert_eq!(yes.y, no.y);
        e.answer(false);
        ask(&mut e, json!({}));
        assert!(e.banner.is_empty());
    }

    #[test]
    fn the_window_whole() {
        let mut e = Editor::default();
        e.set_message(Some("No score."));
        let t = ask(&mut e, json!({}));
        assert!(t.starts_with("W\nC 1.000 1.000 1.000 1.000\nR 0.000 0.000 900.000 600.000\n") && over(&t) == ["Zoom: 9.00", "No score."],
                "no pages: the message on the paper, a toast, no palette: {t}");
        assert!(t.ends_with("U\n") && texts(&t).iter().any(|t| t == "Layout"), "the toolbar last");
        // a score shown: the palette under what goes over the score, its paper the pages'
        e.set_message(None);
        e.clear_toasts();
        let shown = json!({ "native": false, "view": { "layout": true, "w": 900, "h": 600, "gutter": 80, "toolbar": 94, "ui": 1 } });
        let t = ask(&mut e, shown.clone());
        assert!(t.contains("K 0.000 94.000 80.000 506.000\n") && over(&t)[..2] == ["V1", "V2"] && over(&t).last().unwrap() == "Zoom: 9.00", "{:?}", over(&t));
        e.palette = false;
        assert_eq!(over(&ask(&mut e, shown)), ["Zoom: 9.00"]);
    }

    #[test]
    fn a_missing_font_said() {
        struct Bare;
        impl Fonts for Bare {
            fn measure(&self, f: &str, px: f64, b: bool, i: bool, s: &str) -> (f64, f64) { MockFonts.measure(f, px, b, i, s) }
            fn has(&self, face: &str) -> bool { face == "Arial" }
        }
        let mut e = Editor::default();
        let op = json!({ "mx": 0, "my": 0, "view": { "layout": true, "w": 900, "h": 600, "gutter": 80, "toolbar": 94, "ui": 1 } });
        let given = Given { tables: vec![], ribbon: crate::ribbon_view::frame(&op, &Bare) };
        assert!(given.ribbon["icons"] == false && given.ribbon["music"] == false);
        let r = run(&op, &mut e, &NONE, &Layout::default(), &[], None, &Bare, given).unwrap();
        assert!(over(r["text"].as_str().unwrap()).iter().any(|t| t == "The Leland music font was not found."));
    }
}
