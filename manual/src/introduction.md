# Introduction

Ravel is a score editor for your MIDI. It engraves the MIDI in your DAW, or in a MIDI file, as pages you can edit,
print and play from, and writes your edits and markings back as MIDI.

It runs inside REAPER, where its action and button are called *Score Editor*, and as an app of its own on MIDI files.
It's in alpha: macOS first, Windows and Linux in testing.

- **The MIDI**, REAPER's tracks or a `.mid` file, is engraved as the score.
- **The score**, the pages you edit, writes its notes and markings back to the MIDI, through MIDI profiles.
- **Export** makes PDF, PNG, SVG and MusicXML of the score, and of each player's part.

A marking sends nothing until its instrument has a [MIDI profile](midi/profiles.md). How edits to the score reach
the MIDI, and the other way round, is up to the [Link mode](midi/link-mode.md).

## Using this manual

Each entry is one thing Ravel does, in the order of the feature list on [the site](https://xaviergerd.github.io/ravel/).
In the editor, *Manual* on the View tab opens it in your browser.
Search with <kbd>S</kbd> or the magnifier at the top. The printer button puts the whole manual on one page, to print or
save as a PDF. Entries shown greyed out in the sidebar are still to be written.
