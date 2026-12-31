//! The manual, built in (build.rs: manual/, by mdBook), opened from the user's own folder: View's Manual writes it
//! out, to ScoreEditor/Manual in REAPER's resource folder (the app's own folder, in the app), once a book (a new
//! Ravel's replaces it), then its shortcuts (js/shortcuts.js, as shortcuts.rs's `script` writes them: the system's
//! names for the keys, the user's own where they gave others, the shortcut REAPER has for the editor) every time, and the browser opens it there. No
//! manual built in, or none written: the one online (update::MANUAL).

use std::path::{Path, PathBuf};

use score_core::bindings::Bindings;
use score_core::shortcuts;

include!(concat!(env!("OUT_DIR"), "/manual.rs"));

/// what says which book a folder has (its BUILT)
const MARK: &str = ".built";

/// the system the keys are named for (the manual's keys.js: Command and Option on macOS)
fn system() -> &'static str {
    if cfg!(target_os = "macos") { "macos" } else if cfg!(windows) { "windows" } else { "linux" }
}

/// the manual opened in the browser: written out under `resources` (REAPER's resource folder), with the shortcut
/// REAPER has for the editor (`toggle`: none, not set or not in REAPER) and the user's keys, else the one online
pub fn open(resources: &str, toggle: Option<&str>, keys: &Bindings) {
    let dir = Path::new(resources).join("ScoreEditor").join("Manual");
    let at = (!resources.is_empty() && Path::new(resources).is_dir()).then(|| write(&dir, FILES, BUILT, toggle, keys)).flatten();
    crate::update::open(&at.map_or_else(|| crate::update::MANUAL.to_owned(), |p| url(&p)));
}

/// the book written in dir (its files, again if it has another book or none), its shortcuts too: its first page
/// (None: no book, or it couldn't be written)
pub fn write(dir: &Path, files: &[(&str, &[u8])], built: &str, toggle: Option<&str>, keys: &Bindings) -> Option<PathBuf> {
    if files.is_empty() { return None }
    if std::fs::read_to_string(dir.join(MARK)).ok().as_deref() != Some(built) {
        // (a folder of ours only, with an older book in it: what it no longer has goes)
        if dir.join(MARK).is_file() { std::fs::remove_dir_all(dir).ok()? }
        for (rel, bytes) in files {
            let p = dir.join(rel);
            std::fs::create_dir_all(p.parent()?).ok()?;
            std::fs::write(&p, bytes).ok()?;
        }
        std::fs::write(dir.join(MARK), built).ok()?;
    }
    // (mdBook names it js/shortcuts-<its hash>.js)
    let script = shortcuts::script(Some(system()), toggle.filter(|t| !t.is_empty()), keys);
    for (rel, _) in files.iter().filter(|(rel, _)| is_shortcuts(rel)) { std::fs::write(dir.join(rel), &script).ok()? }
    Some(dir.join("index.html"))
}

/// whether a file of the book is its shortcuts (js/shortcuts.js, or as mdBook names it, js/shortcuts-<hash>.js)
fn is_shortcuts(rel: &str) -> bool {
    rel.strip_prefix("js/shortcuts").and_then(|r| r.strip_suffix(".js")).is_some_and(|r| r.is_empty() || r.starts_with('-'))
}

/// a file's address, for the browser (file:///C:/... on Windows), what's not a letter, a digit or -._~/: escaped
pub fn url(p: &Path) -> String {
    let path = p.to_string_lossy().replace('\\', "/");
    let mut out = String::from(if path.starts_with('/') { "file://" } else { "file:///" });
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) { out.push(b as char) } else { out += &format!("%{b:02X}") }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ravel-manual-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn written_out_once_a_book_its_shortcuts_every_time() {
        let d = dir("write");
        let files: &[(&str, &[u8])] = &[("index.html", b"<p>1</p>"), ("files/a.html", b"a"), ("js/shortcuts-0a1b.js", b"old")];
        let at = write(&d, files, "one", Some("Cmd+Shift+S"), &Bindings::default()).unwrap();
        assert_eq!(at, d.join("index.html"));
        assert_eq!(std::fs::read(d.join("files/a.html")).unwrap(), b"a");
        let js = std::fs::read_to_string(d.join("js/shortcuts-0a1b.js")).unwrap();
        assert!(js.contains("\"toggle\": \"Cmd+Shift+S\"") && js.contains(&format!("\"system\": \"{}\"", system())));
        assert!(js.contains("\"copy\": \"Ctrl+C\""), "{js}");

        // (the same book: not written again, its shortcuts are)
        std::fs::write(d.join("index.html"), "kept").unwrap();
        write(&d, files, "one", None, &Bindings::default()).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("index.html")).unwrap(), "kept");
        assert!(std::fs::read_to_string(d.join("js/shortcuts-0a1b.js")).unwrap().contains("\"toggle\": null"));

        // (another book: the old one's files gone)
        write(&d, &[("index.html", b"<p>2</p>"), ("js/shortcuts-ff.js", b"")], "two", None, &Bindings::default()).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("index.html")).unwrap(), "<p>2</p>");
        assert!(!d.join("files/a.html").exists() && d.join("js/shortcuts-ff.js").is_file());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn no_book_nothing_written() {
        let d = dir("none");
        assert_eq!(write(&d, &[], "", None, &Bindings::default()), None);
        assert!(!d.exists());
    }

    #[test]
    fn its_shortcuts_file() {
        assert!(is_shortcuts("js/shortcuts.js") && is_shortcuts("js/shortcuts-d639c7bd.js"));
        assert!(!is_shortcuts("js/keys-d3575007.js") && !is_shortcuts("js/shortcutsx.js") && !is_shortcuts("shortcuts.js"));
    }

    #[test]
    fn addresses() {
        assert_eq!(url(Path::new("/Users/a b/Library/Application Support/REAPER/ScoreEditor/Manual/index.html")),
                   "file:///Users/a%20b/Library/Application%20Support/REAPER/ScoreEditor/Manual/index.html");
        assert_eq!(url(Path::new(r"C:\Users\Zoé\AppData\Roaming\REAPER\index.html")),
                   "file:///C:/Users/Zo%C3%A9/AppData/Roaming/REAPER/index.html");
    }

    #[test]
    fn the_book_built_in_has_its_shortcuts() {
        // (none built in, as without mdbook: nothing to see)
        if FILES.is_empty() { return }
        assert!(FILES.iter().any(|(rel, _)| *rel == "index.html"));
        assert!(FILES.iter().any(|(rel, _)| is_shortcuts(rel)), "the book's js/shortcuts.js: manual/book.toml's additional-js");
    }
}
