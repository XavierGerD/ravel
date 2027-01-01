<p align="center"><img src="hosts/app/installer/linux/ravel.png" width="96" alt="Ravel's icon: an R and a double barline on a staff"></p>

# Ravel

A score editor for your MIDI. Ravel engraves the MIDI in your DAW, or in a MIDI file, as pages you can edit, print and
play from, and writes your edits and markings back as MIDI.

It runs inside REAPER, where its action and button are called *Score Editor*, and as an app of its own on MIDI files.
It's in alpha: macOS first, Windows and Linux in testing. The site is [docs/index.html](docs/index.html), and the
manual, an entry for each thing Ravel does, is [manual/](manual/README.md), published at
<https://xaviergerd.github.io/ravel/manual/>.

<p align="center"><img src="docs/score.svg" width="520" alt="A page engraved by Ravel: Petite valse, for flute, clarinet, harp and strings"></p>

```mermaid
flowchart LR
    midi["MIDI<br>REAPER's tracks or a .mid file"] -- engraved --> score["The score<br>pages you edit"]
    score -- "notes and markings,<br>through MIDI profiles" --> midi
    score -- export --> out["PDF, PNG, SVG,<br>MusicXML, parts"]
```

A marking sends nothing until its instrument has a MIDI profile. The profile says what it sends: a keyswitch, a CC, a
program change, velocity. The settings a sample library needs beyond that are in
[core/score_core/profiles/SETTINGS.md](core/score_core/profiles/SETTINGS.md).

Several markings can share one CC with different values, such as legato 1 and staccato 2. Wherever a marking starts or
ends, that CC gets the value of the first marking still in force, in the profile's order, else ord.'s value, else 0.
Techniques, mutes and slurs carry on into the next item. A note's own articulations end after an item's last note.

## Install

From the [releases](https://github.com/XavierGerD/ravel/releases):

| | In REAPER | The app |
|---|---|---|
| macOS 10.13+ | `Ravel-REAPER-<version>-macOS.pkg` | `Ravel-<version>-macOS.pkg` |
| Windows 10+, 64-bit | `Ravel-REAPER-<version>-Windows.zip`: unzip, then run `Install.cmd` | `Ravel-<version>-Windows.zip`: unzip and open `Ravel.exe` |
| Linux x86_64 | `Ravel-REAPER-<version>-Linux-x86_64.tar.gz`: unpack, then run `./install.sh` | `Ravel-<version>-Linux-x86_64.tar.gz`: unpack, then run `./install.sh` or `./ravel` |

For REAPER, start it once and close it before installing. On Linux the app needs GTK 4.8 or later (Debian 12, Ubuntu
23.04, Fedora 37), and a General MIDI SoundFont (`fluid-soundfont-gm`) to play the score.

The packages aren't signed yet. macOS blocks one the first time you open it: allow it in System Settings > Privacy &
Security > Open Anyway. Windows may warn about the zip's files too.

### With ReaPack

Ravel is also a [ReaPack](https://reapack.com) repository, for REAPER on macOS, Windows (64-bit) and Linux (x86_64). In
REAPER, choose Extensions > ReaPack > Import repositories, paste this, and click OK:

```
https://github.com/XavierGerD/ravel/raw/main/index.xml
```

Then install *Ravel* from Extensions > ReaPack > Browse packages and restart REAPER. ReaPack updates it from there. Use
ReaPack or a package from the releases, not both: they put the same extension in UserPlugins. On Windows the action is
*Script: Score Editor.lua*, and the toolbar button and opening at startup come only with the release's `Install.cmd`.

[index.xml](index.xml) is made from the published releases by [tools/reapack_index.py](tools/reapack_index.py), run
by [.github/workflows/reapack.yml](.github/workflows/reapack.yml) whenever a release is published, edited or deleted.
Each release carries the extension's file for each system for it (build.yml).

## How it's built

```mermaid
flowchart TB
    hosts["<b>hosts/</b><br>reaper: Ravel in REAPER<br>app: Ravel on a MIDI file"]
    systems["<b>a window and its drawing for each system</b><br>macos/score_mac<br>windows/score_win<br>linux/score_linux"]
    core["<b>core/</b><br>the editor: no DAW, no windows"]
    hosts --> systems --> core
    hosts --> core
```

A host depends on the core, never the core on a host, and no host on another. When a second host needs something
from `hosts/reaper`, it moves to `core/`, or to a system's folder if it belongs to a system.

```
core/
  score_core/       the score: model, layout, drawing, edits, menus, keys, export, MIDI profiles
  score_host/       `Host`: what the core asks of a DAW
  file_host/        `Host` with no DAW: a MIDI file and its .rv sidecar, undo, playback
  score_ffi/        the editor's frames and its ScoreCore_* functions, on any host
  score_scene/      what every window shares: the drawing, the view, the mouse and keys
macos/score_mac/    the window and drawing on macOS, with appkit/ (Objective-C)
windows/score_win/  the window and drawing on Windows
linux/score_linux/  the drawing, view, mouse and keys on Linux
hosts/
  app/              the app: appkit/ on macOS, src/win on Windows, src/linux (GTK 4) on Linux
  reaper/
    reaper_host/    `Host` on REAPER's API
    reaper_mac/     the macOS extension, with extension/ (Objective-C)
    score_view/     the Windows extension
    reaper_linux/   the Linux extension, in a SWELL window
    scripts/, setup/  the action, startup block, fonts and toolbar button on Windows
    window_spike/   an experiment with REAPER's docked windows (not in the workspace)
assets/             the fonts: Leland, LelandText, Lucide
docs/               the site
tests/, tools/      the Python suites, the test runner, and scripts
```

The crates form one Cargo workspace, so they share a `Cargo.lock` and a `target/` at the root.

## Building

You need Rust. On macOS, also the Xcode command line tools and both targets
(`rustup target add aarch64-apple-darwin x86_64-apple-darwin`). On Windows, Visual Studio's C++ build tools. On
Debian or Ubuntu, `build-essential pkg-config`, plus `libgtk-4-dev libasound2-dev` for the app.

| | In REAPER | The app |
|---|---|---|
| macOS | `hosts/reaper/build_mac.sh` → `hosts/reaper/dist/UserPlugins/reaper_ScoreEditor.dylib` | `hosts/app/build_mac.sh` → `hosts/app/build/Ravel.app` |
| Windows | `hosts\reaper\install.ps1` builds and installs it | `cargo build --release --bin ravel` in `hosts\app` |
| Linux | `hosts/reaper/build_linux.sh` → `hosts/reaper/dist/UserPlugins/reaper_ScoreEditor.so` | `cargo run --release --manifest-path hosts/app/Cargo.toml --bin ravel` |

On macOS and Linux, `hosts/reaper/install.sh` copies the built extension into REAPER (close REAPER first).

The packages:

| | In REAPER, into `hosts/reaper/installer/out/` | The app, into `hosts/app/build/` |
|---|---|---|
| macOS | `hosts/reaper/installer/macos/build_pkg.sh` | `hosts/app/installer/build_pkg.sh` |
| Windows | `hosts\reaper\installer\windows\build_zip.ps1` | `hosts\app\installer\windows\build_zip.ps1` |
| Linux | `hosts/reaper/installer/linux/build_tar.sh` | `hosts/app/installer/linux/build_tar.sh` |

## Tests

Most of the editor's tests are Rust: `cargo test` in a crate runs its own, and `core/score_ffi/tests` drives the whole
editor on a file host and a fake DAW. The suites in `tests/test_*.py` are still Python, and need `lupa` and `pillow`:

```sh
python3 -m venv .venv && .venv/bin/pip install lupa pillow
.venv/bin/python tests/run.py
```

`tests/run.py` builds the core's library, then runs the Python suites and each crate's `cargo test`, but only the ones
whose inputs changed since they last passed. `-n` shows what would run and why, `--all` runs everything, and a name
(`undo`, `cargo:`) runs only the suites that match it. `tests/reaper_rt` has the scripts that run the editor in a real
REAPER.

The export's pages are tested pixel by pixel: `linux/score_linux/tests/visual.rs` opens each project in
`linux/score_linux/tests/visual/` (`<name>/score.mid` and its `.rv`), exports its score as PNG pages as Ravel on Linux
does, and compares them with those kept in `<name>/expected/`. The one there now, `concerto`, is
`examples/Concerto Test.rpp` saved as Ravel's app saves a project, with its MIDI profile in `profiles/`. The pages are
drawn in software with the fonts kept there, so they're the same on any system. When a page differs, the test fails, and what it drew, with where it differs in
red, is in `target/visual/<name>/` (on GitHub, the run's `visual-diff` artifact). After a change that's meant to change
the pages, keep the new ones and commit them:

```sh
cd linux/score_linux && cargo test --test visual -- --ignored bless
```

To add a project, save one from Ravel's app as `score.mid` in a folder of its own there, and run the same command.

## Releasing

GitHub builds and tests every push to `main` on macOS, Windows and Linux, and keeps the packages as the run's
artifacts. To release:

1. Set `version` under `[workspace.package]` in the root `Cargo.toml`: every crate and package takes it from there.
   Run `cargo update --workspace` so `Cargo.lock` has it too.
2. Commit, and push the tag `v<version>`.
3. GitHub makes a draft release with the six packages. Publish it, and the site picks it up.
