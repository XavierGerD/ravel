<p align="center"><img src="hosts/app/installer/linux/ravel.png" width="96" alt="Ravel's icon: an R and a double barline on a staff"></p>

# Ravel

Ravel is a score editor for MIDI. It takes the MIDI in your DAW, or in a MIDI file, and engraves it as a score you can
edit, print and play from. Your edits and markings are written back to the MIDI.

Ravel runs inside REAPER, where its action and toolbar button are called *Score Editor*. It also runs as a standalone
app that opens MIDI files. It's in alpha: macOS is the main platform, and Windows and Linux are still in testing. The
website's source is [docs/index.html](docs/index.html). The manual has an entry for each feature. Its source is in
[manual/](manual/README.md), and it's published at <https://xaviergerd.github.io/ravel/manual/>.

<p align="center"><img src="docs/score.svg" width="520" alt="A page engraved by Ravel: Petite valse, for flute, clarinet, harp and strings"></p>

```mermaid
flowchart LR
    midi["MIDI<br>REAPER's tracks or a .mid file"] -- engraved --> score["The score<br>pages you edit"]
    score -- "notes and markings,<br>through MIDI profiles" --> midi
    score -- export --> out["PDF, PNG, SVG,<br>MusicXML, parts"]
```

Markings only change the MIDI once their instrument has a MIDI profile. The profile says what each marking sends: a
keyswitch, a CC, a program change or a velocity. Some sample libraries need more settings than that, and those are
described in [core/score_core/profiles/SETTINGS.md](core/score_core/profiles/SETTINGS.md).

Several markings can share a CC by using different values, for example legato at 1 and staccato at 2. Each time one of
them starts or ends, the CC takes the value of the first marking still in force, in the order the profile lists them.
If none is in force, it takes ord.'s value, or 0 if there's no ord. Techniques, mutes and slurs stay in force from one
item into the next, but articulations on a single note end after the item's last note.

## Install

Download the package for your system from the [releases](https://github.com/XavierGerD/ravel/releases):

| | REAPER extension | Standalone app |
|---|---|---|
| macOS 10.13+ | `Ravel-REAPER-<version>-macOS.pkg` | `Ravel-<version>-macOS.pkg` |
| Windows 10+, 64-bit | `Ravel-REAPER-<version>-Windows.zip`: unzip, then run `Install.cmd` | `Ravel-<version>-Windows.zip`: unzip and open `Ravel.exe` |
| Linux x86_64 | `Ravel-REAPER-<version>-Linux-x86_64.tar.gz`: unpack, then run `./install.sh` | `Ravel-<version>-Linux-x86_64.tar.gz`: unpack, then run `./install.sh` or `./ravel` |

Before you install the REAPER extension, open REAPER once and quit it. On Linux, the app needs GTK 4.8 or later
(Debian 12, Ubuntu 23.04 or Fedora 37), plus a General MIDI SoundFont (`fluid-soundfont-gm`) to play scores.

The packages aren't signed yet, so macOS blocks them the first time you open one. To allow it, go to System Settings >
Privacy & Security and click Open Anyway. Windows may also warn you about the files in the zip.

### With ReaPack

You can also install the REAPER extension through [ReaPack](https://reapack.com), on macOS, Windows (64-bit) and Linux
(x86_64). In REAPER, choose Extensions > ReaPack > Import repositories, paste this URL and click OK:

```
https://github.com/XavierGerD/ravel/raw/main/index.xml
```

Then install *Ravel* from Extensions > ReaPack > Browse packages and restart REAPER. ReaPack keeps it up to date from
then on. Install it through ReaPack or from a release package, but not both, since they put the same extension in
UserPlugins. On Windows the action is called *Script: Score Editor.lua*. The toolbar button, and opening Ravel when
REAPER starts, only come with the release's `Install.cmd`.

[tools/reapack_index.py](tools/reapack_index.py) generates [index.xml](index.xml) from the published releases.
[.github/workflows/reapack.yml](.github/workflows/reapack.yml) runs it whenever a release is published, edited or
deleted. Each release includes the extension for every system, built by build.yml.

## How it's built

```mermaid
flowchart TB
    hosts["<b>hosts/</b><br>reaper: Ravel in REAPER<br>app: Ravel on a MIDI file"]
    systems["<b>a window and its drawing for each system</b><br>macos/score_mac<br>windows/score_win<br>linux/score_linux"]
    core["<b>core/</b><br>the editor: no DAW, no windows"]
    hosts --> systems --> core
    hosts --> core
```

Hosts depend on the core. The core never depends on a host, and hosts don't depend on each other. If a second host
needs code from `hosts/reaper`, move that code to `core/`, or to one system's folder if only that system uses it.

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

All the crates are in one Cargo workspace, so they share the `Cargo.lock` and `target/` at the root.

## Building

You need Rust on every system. On macOS you also need the Xcode command line tools and both Apple targets
(`rustup target add aarch64-apple-darwin x86_64-apple-darwin`). On Windows you need Visual Studio's C++ build tools.
On Debian or Ubuntu, install `build-essential pkg-config`, and `libgtk-4-dev libasound2-dev` as well to build the app.

| | REAPER extension | Standalone app |
|---|---|---|
| macOS | `hosts/reaper/build_mac.sh` → `hosts/reaper/dist/UserPlugins/reaper_ScoreEditor.dylib` | `hosts/app/build_mac.sh` → `hosts/app/build/Ravel.app` |
| Windows | `hosts\reaper\install.ps1` builds and installs it | `cargo build --release --bin ravel` in `hosts\app` |
| Linux | `hosts/reaper/build_linux.sh` → `hosts/reaper/dist/UserPlugins/reaper_ScoreEditor.so` | `cargo run --release --manifest-path hosts/app/Cargo.toml --bin ravel` |

On macOS and Linux, close REAPER and run `hosts/reaper/install.sh` to copy the extension you built into it.

To build the install packages:

| | REAPER extension, built into `hosts/reaper/installer/out/` | Standalone app, built into `hosts/app/build/` |
|---|---|---|
| macOS | `hosts/reaper/installer/macos/build_pkg.sh` | `hosts/app/installer/build_pkg.sh` |
| Windows | `hosts\reaper\installer\windows\build_zip.ps1` | `hosts\app\installer\windows\build_zip.ps1` |
| Linux | `hosts/reaper/installer/linux/build_tar.sh` | `hosts/app/installer/linux/build_tar.sh` |

## Tests

Most of the tests are in Rust. `cargo test` in a crate's folder runs that crate's tests, and `core/score_ffi/tests`
runs the whole editor against a file host and a fake DAW. The suites in `tests/test_*.py` are still in Python and need
`lupa` and `pillow`:

```sh
python3 -m venv .venv && .venv/bin/pip install lupa pillow
.venv/bin/python tests/run.py
```

`tests/run.py` builds the core library, then runs the Python suites and each crate's `cargo test`. It skips any whose
inputs haven't changed since they last passed. Use `-n` to see what would run and why, `--all` to run everything, or a
name such as `undo` or `cargo:` to run only the suites that match it. The scripts in `tests/reaper_rt` run the editor
inside REAPER itself.

The exported pages are checked pixel by pixel. `linux/score_linux/tests/visual.rs` opens each project in
`linux/score_linux/tests/visual/` (a `<name>/score.mid` and its `.rv` file), exports the score as PNG pages the way
Ravel does on Linux, and compares them with the pages saved in `<name>/expected/`. There's one project so far,
`concerto`, which is `examples/Concerto Test.rpp` saved from Ravel's app. Its MIDI profile is in `profiles/`. The
pages are drawn in software with the fonts in that folder, so they come out the same on every system. If a page
doesn't match, the test fails and saves what it drew to `target/visual/<name>/`, with the differences in red. On
GitHub, you'll find them in the run's `visual-diff` artifact. When you make a change that's meant to alter the pages,
accept the new ones and commit them:

```sh
cd linux/score_linux && cargo test --test visual -- --ignored bless
```

To add a project, save it from Ravel's app as `score.mid` in a new folder under `linux/score_linux/tests/visual/`, then
run the same command.

## Releasing

GitHub Actions builds and tests every push to `main` on macOS, Windows and Linux, and saves the packages as artifacts
of the run. To release:

1. Set `version` under `[workspace.package]` in the root `Cargo.toml`. Every crate and package takes its version from
   there. Then run `cargo update --workspace` so `Cargo.lock` picks it up too.
2. Commit, then push the tag `v<version>`.
3. GitHub creates a draft release with the six packages. Once you publish it, the website picks it up.
