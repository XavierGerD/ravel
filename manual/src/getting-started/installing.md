# Installing

Download a package from the [releases](https://github.com/XavierGerD/ravel/releases). *Ravel-REAPER* is for REAPER.
*Ravel* is the standalone app.

| | In REAPER | The app |
|---|---|---|
| macOS 10.13+ | `Ravel-REAPER-<version>-macOS.pkg` | `Ravel-<version>-macOS.pkg` |
| Windows 10+, 64-bit | `Ravel-REAPER-<version>-Windows.zip` | `Ravel-<version>-Windows.zip` |
| Linux x86_64 | `Ravel-REAPER-<version>-Linux-x86_64.tar.gz` | `Ravel-<version>-Linux-x86_64.tar.gz` |

If you've never started REAPER, start it once and quit it before you install.

## macOS

1. Open the installer. It isn't signed yet, so macOS blocks it the first time. To allow it, go to System Settings >
   Privacy & Security and click Open Anyway.
2. Start REAPER. Ravel opens with it. For the standalone app, open Ravel from Applications.

## Windows

1. Unzip `Ravel-REAPER-…-Windows.zip`.
2. Double-click `Install.cmd`. It isn't signed yet, so Windows may warn you first.
3. Start REAPER. The Score Editor is in the Action list. To add its toolbar button, close REAPER and run `Install.cmd`
   again.

The standalone app needs no install. Unzip `Ravel-…-Windows.zip` and open `Ravel.exe`.

## Linux

1. Unpack the `.tar.gz`.
2. Open a terminal in its folder and run `./install.sh`. You can also run the app from there with `./ravel`.
3. Start REAPER. Ravel opens with it. For the standalone app, open Ravel from your applications.

The app needs GTK 4.8 or later, which comes with Debian 12, Ubuntu 23.04 and Fedora 37. To play the score, it needs a
General MIDI SoundFont. Install one with `sudo apt install fluid-soundfont-gm`.

## With ReaPack

If you use [ReaPack](https://reapack.com), it can install Ravel in REAPER and keep it up to date.

1. In REAPER, choose Extensions > ReaPack > Import repositories.
2. Paste `https://github.com/XavierGerD/ravel/raw/main/index.xml` and click OK.
3. Choose Extensions > ReaPack > Browse packages, find *Ravel*, and install it.
4. Restart REAPER. On macOS and Linux, Ravel opens with it.

Install Ravel with ReaPack or from a package, not both. On Windows, the Score Editor is *Script: Score Editor.lua* in
the Action list. ReaPack doesn't add its toolbar button or open it at startup: for those, use `Install.cmd`.

## See also

- [Standalone app for MIDI files](../files/standalone-app.md)
