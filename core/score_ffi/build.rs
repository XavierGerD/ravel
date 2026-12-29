// The manual (manual/, built by mdBook) built into the editor, which View's Manual writes out and opens (src/manual.rs).
// The book is RAVEL_MANUAL's, a folder mdBook built (as the release's builds have it: .github/workflows/build.yml; a
// relative one, from the repository's root), else built here by the mdbook on the PATH, else there's none (and an
// empty RAVEL_MANUAL): the editor opens the one online. What it writes:
// $OUT_DIR/manual.rs, FILES (each file's path in the book and its bytes) and BUILT (what tells one book from another).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let manual = here.join("../../manual");
    println!("cargo:rerun-if-env-changed=RAVEL_MANUAL");
    for p in ["src", "js", "book.toml"] { println!("cargo:rerun-if-changed={}", manual.join(p).display()) }
    // (what the manual's entries include of the rest of the repository)
    println!("cargo:rerun-if-changed={}", here.join("../score_core/profiles/SETTINGS.md").display());

    let book = match std::env::var_os("RAVEL_MANUAL").filter(|d| !d.is_empty()) {
        Some(dir) => {
            // (a relative one: from the repository's root)
            let dir = here.join("../..").join(dir);
            assert!(dir.join("index.html").is_file(), "RAVEL_MANUAL={}: no manual built there", dir.display());
            println!("cargo:rerun-if-changed={}", dir.display());
            Some(dir)
        }
        None => {
            let dir = out.join("manual");
            let built = Command::new("mdbook").arg("build").arg(&manual).arg("-d").arg(&dir).output();
            match built {
                Ok(o) if o.status.success() && dir.join("index.html").is_file() => Some(dir),
                _ => {
                    println!("cargo:warning=the manual isn't built in (no mdbook, or it failed): View's Manual opens the one online");
                    None
                }
            }
        }
    };

    let mut files = Vec::new();
    if let Some(book) = &book { walk(book, book, &mut files) }
    files.sort();
    // (FNV-1a of every path and its bytes)
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut src = String::from("/// the manual's files: their paths in the book, their bytes\npub static FILES: &[(&str, &[u8])] = &[\n");
    for (rel, abs) in &files {
        for b in rel.bytes().chain(std::fs::read(abs).unwrap()) { hash = (hash ^ b as u64).wrapping_mul(0x100000001b3) }
        writeln!(src, "    ({rel:?}, include_bytes!({:?})),", abs.display().to_string()).unwrap();
    }
    writeln!(src, "];\n/// which book it is\npub const BUILT: &str = \"{hash:016x}\";").unwrap();
    std::fs::write(out.join("manual.rs"), src).unwrap();
}

/// every file under dir, by its path from the book's root (with /)
fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() { walk(root, &p, out); continue }
        let rel = p.strip_prefix(root).unwrap().components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        if rel == ".nojekyll" { continue }
        out.push((rel, p));
    }
}
