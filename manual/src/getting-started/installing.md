# Installing

Download the package you want from the [releases](https://github.com/XavierGerD/ravel/releases): *Ravel-REAPER* for
REAPER, or *Ravel* for the standalone app.

| | In REAPER | The app |
|---|---|---|
| macOS 10.13+ | `Ravel-REAPER-<version>-macOS.pkg` | `Ravel-<version>-macOS.pkg` |
| Windows 10+, 64-bit | `Ravel-REAPER-<version>-Windows.zip` | `Ravel-<version>-Windows.zip` |
| Linux x86_64 | `Ravel-REAPER-<version>-Linux-x86_64.tar.gz` | `Ravel-<version>-Linux-x86_64.tar.gz` |

For REAPER, start it once if you never have, then quit it, before you install.

## macOS

1. Open the installer. It isn't signed yet, so macOS blocks it the first time: allow it in System Settings, Privacy &
   Security, with Open Anyway.
2. Start REAPER, and the editor opens with it. Or open Ravel from Applications.

## Windows

1. Unzip `Ravel-REAPER-…-Windows.zip`.
2. Double-click `Install.cmd`. It isn't signed yet, so Windows may warn you first.
3. Start REAPER: the Score Editor is in the Action list. For its toolbar button, close REAPER and run `Install.cmd`
   again.

For the standalone app, unzip `Ravel-…-Windows.zip` and open `Ravel.exe`: there's nothing to install.

## Linux

1. Unpack the `.tar.gz`.
2. In a terminal in its folder, run `./install.sh`. The app can also run from there with `./ravel`.
3. Start REAPER, and the editor opens with it. Or open Ravel from your applications.

The app needs GTK 4.8 or later (Debian 12, Ubuntu 23.04, Fedora 37). To hear the score, it needs a General MIDI
SoundFont: `sudo apt install fluid-soundfont-gm`.

## See also

- [Standalone app for MIDI files](../files/standalone-app.md)
