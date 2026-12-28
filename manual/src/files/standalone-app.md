# Standalone app for MIDI files

The Ravel app is the same editor as in REAPER, with the same pages, note entry and markings, in a window of its own.
It opens and saves MIDI files. It's in alpha: macOS first, Windows and Linux in testing.

## Your file stays a MIDI file

Save writes ordinary MIDI that any DAW can open. The layout and markings that MIDI can't hold go in a small `.rv`
file beside it: keep the two together.

## Start from nothing

Pick your instruments and begin with empty pages, no MIDI file needed.

## Hear it

The app plays the score with the instruments built into macOS or Windows. On Linux it needs a General MIDI
SoundFont: `sudo apt install fluid-soundfont-gm`. It can also send the score over MIDI to a synth or another app.

## See also

- [Installing](../getting-started/installing.md)
