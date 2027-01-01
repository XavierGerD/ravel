//! The tests' driver itself (common/): the editor opened on a project, its pages read back, a note clicked and changed.
use crate::common;
use common::*;

#[test]
fn the_driver_drives() {
    let _one = alone();
    let s = Session::new(flute(8.0, &quarters(0, &[72, 74, 76, 77, 79, 81, 83, 84])));
    let heads = s.heads();
    assert_eq!(heads.len(), 8, "a notehead a note: {heads:?}");
    let found = s.find(json!({}));
    assert_eq!(found.len(), 8);
    for (h, n) in heads.iter().zip(&found) {
        let c = s.hit_center(n);
        assert!((h.0 - c.0).abs() < 2.0 && (h.1 - c.1).abs() < 2.0, "drawn where the layout has it: {h:?} {c:?}");
    }
    s.click(heads[0]);
    assert!(s.notes()[0].sel, "the note clicked is selected");
    s.keys(&[UP]);
    assert_eq!(s.notes()[0].p, 74, "a step up, C to D");
    assert_eq!(s.undo().len(), 1, "{:?}", s.undo());
}
