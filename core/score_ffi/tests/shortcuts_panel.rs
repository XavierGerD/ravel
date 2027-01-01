//! The Shortcuts panel (View tab: Settings, then Shortcuts...): a shortcut's key given another by a click and a key,
//! saved as the user's, the score answering to it; Reset all, and a saved key read by a new editor.
use crate::common;
use common::edit::*;
use common::*;

/// the panel's cell of a shortcut's column (k1: its first key), scrolled into view
fn cell(s: &Session, id: &str, col: &str) -> Value {
    let row = list(&s.st()["shortcuts"]["ids"]).iter().position(|i| i == id).unwrap_or_else(|| panic!("no row {id}")) as u64 + 1;
    for _ in 0..40 {
        let p = s.st()["shortcuts"].clone();
        if let Some(c) = list(&p["cells"]).into_iter().find(|c| c["row"] == row && c["col"] == col) { return c }
        s.key(1885824110);                                  // (Page Down)
        s.idle(1);
    }
    panic!("{id} {col}: not shown")
}
fn at(c: &Value) -> P { (num(&c["x"]) + num(&c["w"]) / 2.0, num(&c["y"]) + num(&c["h"]) / 2.0) }
fn open(s: &Session) { s.settings_click("shortcuts"); s.idle(2) }

#[test]
fn a_key_given_and_used() {
    let _one = alone();
    let s = edit(scale());
    open(&s);
    let t: Vec<String> = s.texts().into_iter().map(|o| o.s).collect();
    for w in ["Shortcuts", "Opening the editor", "Note input", "Start note input", "Reset all", "Done"] {
        assert!(t.iter().any(|x| x == w), "{w} drawn: {t:?}");
    }
    // (Slur: S, given J)
    s.click(at(&cell(&s, "slur", "k1")));
    assert_eq!(s.st()["shortcuts"]["waiting"], "slur:S");
    s.keys(&[b'j' as i64]);
    assert!(s.st()["shortcuts"]["waiting"].is_null());
    assert_eq!(s.setting("shortcuts"), r#"{"slur:S":"J"}"#, "saved as the user's");
    s.click(at(&s.st()["shortcuts"]["done"]));
    assert!(s.st()["shortcuts"].is_null() && !s.st()["settings"].is_null(), "Done: back to Settings");
    s.key(ESC);

    s.pick_to(0, 1);
    s.typed("s");
    assert!(s.slurs(0).is_empty(), "S no longer slurs");
    s.typed("j");
    assert_eq!(s.slurs(0).len(), 1, "J does");

    // (a new editor reads it; Reset all, and S slurs again)
    let s2 = edit(scale().setting("shortcuts", r#"{"slur:S":"J"}"#));
    open(&s2);
    s2.click(at(&s2.st()["shortcuts"]["reset_all"]));
    assert_eq!(s2.setting("shortcuts"), "{}");
    s2.key(ESC);
    assert!(s2.st()["shortcuts"].is_null(), "Esc: closed");
    s2.key(ESC);
    assert!(s2.st()["settings"].is_null(), "and Settings, with another");
    s2.pick_to(0, 1);
    s2.typed("s");
    assert_eq!(s2.slurs(0).len(), 1);
}

#[test]
fn the_menus_name_the_users_keys() {
    let _one = alone();
    let s = edit(scale().setting("shortcuts", r#"{"focus:Ctrl+F":"Ctrl+Shift+F"}"#));
    s.win(|w| w.last_menu.clear());
    s.tab_menu("view", 0);
    s.idle(2);
    assert!(s.win(|w| w.last_menu.clone()).contains("|Focus on staves\tCtrl+Shift+F|"));
}
