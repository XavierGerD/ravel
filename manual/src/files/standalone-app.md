# Standalone app for MIDI files

The Ravel app is the same editor you get in REAPER, in its own window. It has the same pages, note entry and markings.
It opens and saves MIDI files. It's in alpha. macOS comes first, and Windows and Linux are in testing.

## Your file stays a MIDI file

Saving writes an ordinary MIDI file that any DAW can open. MIDI can't hold the layout and some of the markings, so
Ravel saves those in a small `.rv` file next to it. Keep the two files together.

## Start from nothing

You don't need a MIDI file to start. Pick your instruments, and Ravel gives you empty pages.

## Hear it

On macOS and Windows, the app plays the score with the system's built-in instruments. On Linux, it needs a General
MIDI SoundFont. Install one with `sudo apt install fluid-soundfont-gm`. The app can also send the score over MIDI to a
synth or another app.

## See also

- [Installing](../getting-started/installing.md)
