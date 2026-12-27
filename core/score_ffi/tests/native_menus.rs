//! The editor's popup menus, shown by its extension (ScoreView_ShowMenu): one of each kind (a slur's, a marking's, the
//! dynamics menu, the custom markings' two, the note's, the bar menu, the ribbon's drop-down), each shown once, as it
//! begins, its answer done.
mod common;
use common::edit::{scale, CTRL_E};
use common::*;

fn session(p: Project) -> Session { let s = Session::new(p); s.idle(3); s.win(|w| w.menu_log.clear()); s }
/// the menus shown since the log was cleared: their texts
fn shown(s: &Session) -> Vec<String> { s.win(|w| w.menu_log.iter().map(|m| m.0.clone()).collect()) }
fn once(s: &Session, begins: &str) { let m = shown(s); assert!(m.len() == 1 && m[0].starts_with(begins), "shown once, as it begins: {m:?}") }
fn bez(p: &[f64], t: f64) -> (f64, f64) { let u = 1.0 - t; let b = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t]; (0..4).fold((0.0, 0.0), |a, k| (a.0 + b[k] * p[2 * k], a.1 + b[k] * p[2 * k + 1])) }

#[test]
fn a_slur_s() {
    let _one = alone();
    let s = session(scale());
    s.click(s.heads()[0]);
    s.click_with(s.heads()[2], LMB | SHIFT);
    s.typed("s");
    s.keys(&[ESC]);
    let m = s.marks_of("slur").remove(0);
    let pts: Vec<f64> = list(&m["curve"]["pts"]).iter().map(num).collect();
    let at = |x: f64, y: f64| s.placed().mark_screen(&m, x, y);
    let mid = bez(&pts, 0.5);
    s.click(at(mid.0, mid.1));
    assert_eq!(s.picked(), "slur");
    let h = at(pts[2], pts[3]);
    s.drag(h, (h.0, h.1 - 18.0));
    let reshaped = s.track_data(0, "slurs");
    let m = s.marks_of("slur").remove(0);
    let pts: Vec<f64> = list(&m["curve"]["pts"]).iter().map(num).collect();
    s.win(|w| w.menu_log.clear());
    s.menu(s.placed().mark_screen(&m, pts[0], pts[1]), "Reset shape");
    once(&s, "Reset shape|Delete slur||Hide\tCtrl+Shift+H");
    assert!(!reshaped.is_empty() && s.track_data(0, "slurs").is_empty() && s.last_undo() == "reset slur shape", "its own curve again: {reshaped:?}");
}

#[test]
fn a_hairpin_s() {
    let _one = alone();
    let notes: Vec<N> = (0..12i64).flat_map(|b| (0..4i64).map(move |q| n(b * 4 * Q + q * Q, b * 4 * Q + (q + 1) * Q, 72 + (q % 3) as i32))).collect();
    let bar5 = 16 * Q;
    let s = session(project(vec![track("Flute", vec![item(0.0, 24.0, &notes).ccs(&[C { t: bar5, cc: 11, v: 49, shape: 1, chan: 0 }, cc(bar5 + 2 * Q - 1, 11, 80)])])])
        .setting("page", "1").setting("space", "5").size(1400.0, 1000.0));
    let m = s.marks_of("pin").remove(0);
    s.menu(s.mark_center(&m), "Write as text (cresc.)");
    once(&s, "Hide\tCtrl+Shift+H|Delete\tDelete|Write as text (cresc.)");
    assert!(s.track_data(0, "pins_text") == "16" && s.last_undo() == "hairpin as text", "kept as cresc.: {:?}", s.track_data(0, "pins_text"));
}

#[test]
fn the_dynamics_menu() {
    let _one = alone();
    let s = session(scale().setting("notation_lanes", "0"));
    s.click(s.heads()[0]);
    s.win(|w| w.menu_log.clear());
    s.key_menu(CTRL_E, "mf");
    once(&s, "#Dynamics and accent|ppp|pp|p|mp|mf|f|ff|fff|fp|sfz");
    assert!(s.ccs_of(0, 11).iter().any(|c| (c.t, c.v) == (0, 80)) && s.last_undo() == "dynamic mf");
}

#[test]
fn the_dictionary_s_two() {
    let _one = alone();
    let s = session(scale());
    s.win(|w| { w.input = Some("largo".into()); w.menus = [Pick::Named("Technique and marking dictionary...".into()), Pick::At(1), Pick::Named("Pizzicato".into())].into() });
    s.tab_menu("score", Pick::None);
    s.win(|w| w.input = None);
    let m = shown(&s);
    assert!(m.len() == 3 && m[0].starts_with("Title, subtitle, composer, lyricist...|"), "the Score menu, the dictionary's, the effects': {m:?}");
    assert_eq!(s.data("custom_markings"), "largo|pizzicato");
}

#[test]
fn the_note_s() {
    let _one = alone();
    let s = session(scale().setting("notation_lanes", "0"));
    s.menu(s.heads()[1], "Articulation>Staccato");
    once(&s, ">Alterations|Sharp|Flat|Double sharp|Double flat|<Natural|>Note value|");
    assert!(s.ccs_of(0, 15).iter().any(|c| (c.t, c.v) == (959, 3)) && s.last_undo() == "staccato");
}

#[test]
fn the_bar_menu() {
    let _one = alone();
    let s = session(flute(8.0, &[n(0, Q, 72), n(4 * Q, 5 * Q, 79)]));
    let h = s.heads();
    let at = (h[0].0 + (h[1].0 - h[0].0) * 0.55, h[0].1);
    let text = s.menu_text(at);
    let label = text.split('|').find_map(|p| p.strip_prefix(">Clef from beat")).map(|r| format!("Clef from beat{r}")).expect("its clef item");
    s.win(|w| w.menu_log.clear());
    s.menu(at, format!("{label}>Alto").as_str());
    assert_eq!(shown(&s).len(), 1);
    assert_eq!((label.as_str(), s.clefs(0)), ("Clef from beat 3 of bar 1", vec![(2 * Q, "alto".to_string())]));
}

#[test]
fn the_ribbon_s_drop_down() {
    let _one = alone();
    let s = session(scale());
    s.click(s.button("tab:score").unwrap());
    let b = s.button("bar_numbers").expect("Bar numbers ▼");
    s.win(|w| { w.menu_log.clear(); w.menu = Pick::Named("Hidden".into()) });
    s.click(b);
    s.win(|w| w.menu = Pick::None);
    once(&s, "!Every bar|At the start of each line (page mode)|Hidden|");
    assert!(s.data("bar_numbers") == "none" && s.win(|w| w.menu_log[0].2) as f64 > b.1, "shown below its button, not at the mouse");
}
