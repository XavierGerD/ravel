//! Whether a newer Ravel is out: asked of GitHub once a run, as the first editor opens, in a thread of its own
//! (the editor isn't kept waiting, and nothing is said when there's no answer: offline, no curl). A newer one
//! found is put to the user in a popup in the middle of the score (app.rs: its yes opens the releases page).
//!
//! The version running is the host's (its Cargo.toml's, the release's tag: `version`); none given, as in the
//! tests, nothing is asked. The latest release, as GitHub gives it, is never a draft or a pre-release. It's
//! fetched with curl, which macOS, Windows 10 (since 1803) and Linux have, so the core takes no TLS of its own.

use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

/// where the latest release is asked for, and where the user gets it
const LATEST: &str = "https://api.github.com/repos/XavierGerD/ravel/releases/latest";
pub const RELEASES: &str = "https://github.com/XavierGerD/ravel/releases/latest";
/// the manual (manual/, published with the site), which View's Manual opens when none is built in (manual.rs)
pub const MANUAL: &str = "https://xaviergerd.github.io/ravel/manual/";

static VERSION: OnceLock<&'static str> = OnceLock::new();
static ASKED: AtomicBool = AtomicBool::new(false);
/// the newer version found, until it's been put to the user
static FOUND: Mutex<Option<String>> = Mutex::new(None);

/// the version running (the host's, as it starts)
pub fn version(v: &'static str) { let _ = VERSION.set(v); }

/// the version running, if the host gave it (shown at the ribbon's top right)
pub fn running() -> Option<&'static str> { VERSION.get().copied() }

/// GitHub asked, once a run, if the host gave its version
pub fn check() {
    let Some(&running) = VERSION.get() else { return };
    if ASKED.swap(true, Ordering::SeqCst) { return }
    let _ = std::thread::Builder::new().name("ravel-update-check".into()).spawn(move || {
        if let Some(latest) = latest().filter(|l| newer(l, running)) {
            *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(latest);
        }
    });
}

/// the newer version found and not yet put to the user, taken (once): (it, the one running)
pub fn take() -> Option<(String, &'static str)> {
    let found = FOUND.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    Some((found, VERSION.get().copied().unwrap_or("")))
}

/// what the banner says of it
pub fn text(latest: &str, running: &str) -> String {
    format!("Ravel {latest} is out. You have {running}.")
}

/// the latest release's version, as GitHub has it (None: no answer)
fn latest() -> Option<String> {
    let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    cmd.args(["-fsSL", "--max-time", "15", "-H", "Accept: application/vnd.github+json", "-A", "Ravel-update-check", LATEST])
        .stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);          // (CREATE_NO_WINDOW: no console shown for it)
    }
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    tag(&serde_json::from_slice(&out.stdout).ok()?)
}

/// a release's version, its tag without the v
fn tag(release: &Value) -> Option<String> {
    let t = release["tag_name"].as_str()?.trim();
    let v = t.strip_prefix(['v', 'V']).unwrap_or(t);
    (!v.is_empty() && v.starts_with(|c: char| c.is_ascii_digit())).then(|| v.to_string())
}

/// whether version a comes after b: their numbers compared in turn (1.10 after 1.9; 1.0 the same as 1.0.0),
/// what follows a number's digits (-beta) left out
pub fn newer(a: &str, b: &str) -> bool {
    let nums = |v: &str| -> Vec<u64> {
        v.split('.').map(|p| p.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)).collect()
    };
    let (mut a, mut b) = (nums(a), nums(b));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

/// a page opened in the user's browser: the releases page (a newer Ravel's popup), the manual (View's Manual: manual.rs)
pub fn open(url: &str) {
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = Command::new("open"); c.arg(url); c
    } else if cfg!(windows) {
        let mut c = Command::new("rundll32"); c.args(["url.dll,FileProtocolHandler", url]); c
    } else {
        let mut c = Command::new("xdg-open"); c.arg(url); c
    };
    let _ = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn versions_compared() {
        assert!(newer("0.1.2", "0.1.1"));
        assert!(newer("0.2.0", "0.1.9"));
        assert!(newer("0.1.10", "0.1.9"), "as numbers, not text");
        assert!(newer("1.0", "0.9.9"));
        assert!(!newer("0.1.1", "0.1.1"));
        assert!(!newer("0.1", "0.1.0"), "a missing number: 0");
        assert!(!newer("0.1.0", "0.1.1"));
        assert!(!newer("0.1.1-beta", "0.1.1"), "what follows the digits: left out");
    }

    #[test]
    fn a_releases_tag() {
        assert_eq!(tag(&json!({ "tag_name": "v0.1.1" })).as_deref(), Some("0.1.1"));
        assert_eq!(tag(&json!({ "tag_name": "0.2.0" })).as_deref(), Some("0.2.0"));
        assert_eq!(tag(&json!({ "tag_name": "nightly" })), None);
        assert_eq!(tag(&json!({ "message": "Not Found" })), None, "no release: nothing said");
    }

    #[test]
    fn what_the_banner_says() {
        assert_eq!(text("0.2.0", "0.1.1"), "Ravel 0.2.0 is out. You have 0.1.1.");
    }
}
