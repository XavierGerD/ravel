//! What the editor keeps of the host's data (score_core/src/reads.rs) after the core's own writes: a take's data as
//! it's kept (its content key) is what a fresh read gives, inside an undo block and outside one. And what the
//! project keeps read whole (score_core/src/project.rs).
use crate::common;
use common::*;

/// the CCs the score reads, and the dynamics': the notation lanes a take keeps
const LANES: &str = "15,16,18,19,20,24,25,64,102,103,111,11";

fn take_data(clip: Clip) -> String { unsafe { text(score_ffi::ScoreCore_TakeData(clip.0)) } }
/// a take's data as the editor keeps it, and as it reads it after a change from outside
fn kept_and_fresh(h: &FileHost, clip: Clip) -> (String, String) {
    let kept = take_data(clip);
    h.project_dirty();
    (kept, take_data(clip))
}

#[test]
fn the_core_s_writes_are_kept_as_written() {
    let _one = alone();
    let p = project(vec![track("Flute", vec![item(0.0, 4.0, &[n(0, Q, 72), n(Q, 2 * Q, 74)]), item(4.0, 4.0, &[n(0, Q, 76)])]).data("midi_profile", "Sample")]);
    let h = bare(&p);
    let tr = h.track_at(0).unwrap();
    let (take, other) = (h.track_clips(tr)[0], h.track_clips(tr)[1]);
    let settle = || {
        let tracks = call!(ScoreCore_Collect, "{}")["tracks"].clone();
        for t in list(&tracks) { unsafe { score_ffi::ScoreCore_SourceInput(h.track_at(t.as_i64().unwrap() as i32).unwrap().0, c"".as_ptr()) }; }
        unsafe { score_ffi::ScoreCore_Reads(c"collected".as_ptr(), std::ptr::null_mut(), 0) };
        take_data(take);
        take_data(other);
    };
    let layer = |json: &str| assert_eq!(unsafe { score_ffi::ScoreCore_LayerWrite(take.0, c(json).as_ptr()) }, 1);
    let lane = |at: i64, v: i32| assert_eq!(unsafe { score_ffi::ScoreCore_LanesInsert(take.0, c(LANES).as_ptr(), c(&format!("0 0 {at} 176 0 15 {v}")).as_ptr()) }, 1);
    let cases: [(&str, &dyn Fn()); 5] = [
        ("a layer written, in an undo block", &|| { h.undo_begin(); layer("[[0,72,480,null,[]]]"); h.undo_end("edit", -1) }),
        ("...outside one", &|| layer("[[0,72,240,null,[]]]")),
        ("notation lanes changed outside an edit (written at once)", &|| lane(480, 3)),
        ("...in an edit (written when it ends)", &|| {
            h.undo_begin();
            score_ffi::ScoreCore_LanesBegin();
            lane(960, 4);
            score_ffi::ScoreCore_LanesEnd(1);
            h.undo_end("edit", -1);
        }),
        ("the written layers synced (a take seen for the first time), in an undo block", &|| {
            for k in ["layer", "voice", "lanes"] { h.clip_set(other, &format!("{EXT}{k}"), ""); }
            h.project_dirty();
            settle();
            h.undo_begin();
            unsafe { score_ffi::ScoreCore_SyncLayers(tr.0, std::ptr::null_mut(), 0) };
            h.undo_end("sync", -1);
        }),
    ];
    for (what, case) in cases {
        settle();
        case();
        for clip in [take, other] {
            let (kept, fresh) = kept_and_fresh(h, clip);
            assert_eq!(kept, fresh, "{what}: what the editor keeps is what's written");
        }
    }
}

#[test]
fn what_the_project_keeps_read_whole() {
    let _one = alone();
    let marks: Vec<String> = (1..=3000).map(|i| format!("dyn|p|{}|{{ABCDEF}}:{}", i * 240, i % 3)).collect();
    let p = project(vec![]).data("hidden_marks", &marks.join("\n"));
    let h = bare(&p);
    assert!(h.project_get_bytes("ScoreEditor", "hidden_marks").unwrap().len() > 60000);
    // (a credit's bytes that aren't UTF-8: kept as they are)
    h.project_set_bytes("ScoreEditor", "credit_title", b"Caf\xe9 \xff");
    let hidden = call!(ScoreCore_ProjectRead, "hidden_marks");
    assert_eq!((hidden.as_object().map(|m| m.len()), &hidden["dyn|p|720000|{ABCDEF}:0"]), (Some(3000), &json!(true)), "a 60 KB value read whole");
    assert_eq!(call!(ScoreCore_ProjectRead, "credits")["title"], "Caf\u{e9} \u{ff}", "a credit's bytes as they are");
}
