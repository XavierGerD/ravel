# Introduction

Ravel is a score editor for MIDI. It reads the MIDI in REAPER or in a MIDI file and engraves it as a score. You can
edit the score, print it and play from it. Ravel writes your edits and markings back to the MIDI.

Ravel exports the score and each player's part as PDF, PNG, SVG and MusicXML.

Ravel runs inside REAPER, where its action is called *Score Editor* and its toolbar button shows Ravel's icon. It also
runs as a standalone app for MIDI files. It's in alpha. macOS comes first, and Windows and Linux are in testing.

Markings send nothing until their instrument has a [MIDI profile](midi/profiles.md). The [Link mode](midi/link-mode.md)
decides which way edits travel between the score and the MIDI.

## Using this manual

Each entry covers one thing Ravel does. The entries follow the order of the feature list on
[the site](https://xaviergerd.github.io/ravel/).

To open the manual from Ravel, click *Manual* on the View tab. It opens in your browser. This copy comes with Ravel,
and it names the keys the way your system does.

Press <kbd>S</kbd> to search, or click the magnifier at the top. The printer button shows the whole manual on one page,
so you can print it or save it as a PDF. Greyed-out entries in the sidebar aren't written yet.
