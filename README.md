# Ravel

A score editor for your MIDI: it engraves it as pages you can edit, and writes your edits and markings back as MIDI.
It works inside REAPER (there its action and button are called *Score Editor*) and as an app of its own, on MIDI files.
In alpha; macOS first, Windows and Linux in testing. The site: [docs/index.html](docs/index.html).

## Install

From the [releases](https://github.com/XavierGerD/ravel/releases):

- `Ravel-REAPER-<version>-macOS.pkg` (macOS 10.13 or later): Ravel in REAPER. Start REAPER once before.
- `Ravel-<version>-macOS.pkg`: the app.
- `Ravel-REAPER-<version>-Windows.zip` (64-bit Windows): Ravel in REAPER. Unzip it, start REAPER once and close it,
  then run `Install.cmd`; its `README.txt` says the rest.
- `Ravel-<version>-Windows.zip` (64-bit Windows 10 or later): the app, `Ravel.exe`, which needs no install.
- `Ravel-REAPER-<version>-Linux-x86_64.tar.gz`: Ravel in REAPER. Unpack it, start REAPER once and close it, then run
  `./install.sh`.
- `Ravel-<version>-Linux-x86_64.tar.gz` (GTK 4.8 or later: Debian 12, Ubuntu 23.04, Fedora 37): the app. Unpack it and
  run `./install.sh`, or `./ravel`. To hear the score it needs a General MIDI SoundFont (`fluid-soundfont-gm`).

They aren't signed yet, so macOS blocks a downloaded package the first time: System Settings > Privacy & Security >
Open Anyway. Windows may warn about the zip's files the same way.

## Folders

```
core/                   the editor itself: no DAW's functions and no system's windows here
  score_core/           the score: model, layout, drawing lists, edits, menus, keys, exports, MIDI profiles
  score_host/           `Host`: what the core asks of a DAW
  file_host/            `Host` with no DAW: a MIDI file, its sidecar, undo, playing
  score_ffi/            the editor's frames, and its ScoreCore_* functions, on whatever host it's given
  score_scene/          what every window shares: the drawing read, the view, pixels, the mouse and keys
macos/score_mac/        the editor's window and drawing on macOS, for any host, with appkit/ (Objective-C)
windows/score_win/      the editor's window and drawing on Windows (Direct2D), for any host
linux/score_linux/      the editor's drawing (in software: tiny-skia), view and window's mouse and keys on Linux, for any host
hosts/                  one folder for each DAW, and one for the app
  app/                  Ravel on its own, on a MIDI file: appkit/ on macOS, src/win on Windows, src/linux (GTK 4) on Linux
  reaper/
    reaper_host/        `Host` on REAPER's API
    reaper_mac/         the macOS extension's Rust, with extension/ (Objective-C)
    score_view/         the Windows extension (windows/score_win in REAPER)
    reaper_linux/       the Linux extension (linux/score_linux in a SWELL window)
    scripts/, setup/    the action, the startup block, the fonts and the button, on Windows
    window_spike/       an experiment with REAPER's docked windows on Windows
assets/                 fonts
docs/                   the site
tests/, tools/          the tests run the editor on a fake REAPER; tests/reaper_rt runs the real one
```

**The rule:** a host depends on the core, never the core on a host, nor one host on another. What a second host turns
out to need from `hosts/reaper` moves to `core/`, or to a folder of its own if it belongs to a system.

A MIDI profile's `settings` (what an instrument library needs beyond its markings' rules) are described in
[core/score_core/profiles/SETTINGS.md](core/score_core/profiles/SETTINGS.md).

(Comments that name `docs/HOSTS.md`, `docs/ROADMAP.md` or `docs/MIDI_PROFILES.md` mean working notes kept outside this
repository.)

## Building on macOS

With the Xcode command line tools and Rust, both macOS targets installed
(`rustup target add aarch64-apple-darwin x86_64-apple-darwin`):

| | |
|---|---|
| `hosts/reaper/build_mac.sh` | the extension, `hosts/reaper/dist/UserPlugins/reaper_ScoreEditor.dylib` |
| `hosts/reaper/install.sh` | puts that extension into REAPER (closed) |
| `hosts/reaper/installer/macos/build_pkg.sh` | builds it and its package, in `hosts/reaper/installer/out/` |
| `hosts/app/build_mac.sh` | the app, `hosts/app/build/Ravel.app` |
| `hosts/app/installer/build_pkg.sh` | builds it and its package, in `hosts/app/build/` |

On Windows, `hosts\reaper\install.ps1` builds the extension with Rust and installs it, and
`hosts\reaper\installer\windows\build_zip.ps1` builds it and its zip, in `hosts\reaper\installer\out\`.
`hosts\app\installer\windows\build_zip.ps1` builds the app (`cargo build --release --bin ravel` in `hosts\app`) and
its zip, in `hosts\app\build\`. Both need Visual Studio's C++ build tools.

## Building on Linux

With Rust and a C toolchain (Debian, Ubuntu: `build-essential pkg-config`; for the app also
`libgtk-4-dev libasound2-dev`):

| | |
|---|---|
| `hosts/reaper/build_linux.sh` | the extension, `hosts/reaper/dist/UserPlugins/reaper_ScoreEditor.so` |
| `hosts/reaper/install.sh` | puts that extension into REAPER (closed), in `~/.config/REAPER` |
| `hosts/reaper/installer/linux/build_tar.sh` | builds it and its package, in `hosts/reaper/installer/out/` |
| `cargo run --release --manifest-path hosts/app/Cargo.toml --bin ravel` | the app |
| `hosts/app/installer/linux/build_tar.sh` | builds it and its package, in `hosts/app/build/` |

## Releasing

GitHub tests and builds every push to `main`, on macOS, Windows and Linux, and keeps the packages as the run's artifacts.
To release, set the same `version` in `hosts/reaper/reaper_mac/Cargo.toml`, `hosts/reaper/score_view/Cargo.toml`,
`hosts/reaper/reaper_linux/Cargo.toml` and `hosts/app/Cargo.toml`, commit, and push the tag `v<version>`: GitHub builds
a draft release with the six packages. Once published there, it shows on the site by itself.

## Tests

`cargo test` in a crate runs its own. The Python suites need `lupa` and `pillow`:

```sh
python3 -m venv .venv && .venv/bin/pip install lupa pillow
.venv/bin/python tests/run.py
```

`tests/run.py` builds the core's library, then runs the Python suites and the crates' `cargo test`: only those that
something they read has changed for since they last passed. `-n` says what would run and why, `--all` runs everything,
a name (`undo`, `cargo:`) only the suites with it in theirs.
