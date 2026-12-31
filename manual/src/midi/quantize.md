# Quantize the score

A part you played in, or a MIDI file of a performance, has notes a little early, a little late, held a little short
or a little long. Ravel writes what it hears, so the score fills up with odd values and stray rests. *Quantize score*
moves the written notes onto a grid. The MIDI isn't changed, so the part still plays exactly as it was played.

## How

1. Select the notes to quantize. To quantize the whole score, select nothing.
2. On the ribbon's MIDI tab, click *Quantize*. With nothing selected, Ravel first warns that the whole score will be
   quantized: click *OK* to go on, or *Cancel*.
3. Set the *Tolerance*: how far off the grid a note can be and still be caught. Then click *OK*.

To quantize one instrument, right-click its name and choose *Quantize this instrument's score*. To quantize only the
selected notes, right-click one of them and choose *Playback*, then *Quantize the selected notes (the score only)*.

*Tolerance* goes from *On the grid only* to *A 16th*:

| Setting | What it catches |
|---|---|
| On the grid only | Only notes that already start on the grid. Their lengths are still written for their full value. |
| A 64th, A 32nd, A dotted 32nd | Notes up to that far from the grid. |
| A 16th | Every note. This is the setting at first. |

A note further off than that stays as it's played. Ravel remembers the setting for next time.

## The grid

The grid counts from the start of each bar, and Ravel picks one for each beat. It uses 16ths, unless 8th-note
triplets, 32nds or 16th-note triplets fit the notes clearly better. In bars counted in 8ths or 16ths, such as 6/8, it
uses straight values only.

## Note values

Each note caught is written for its full value. Its start moves to the nearest line. Its end moves onto the next
note's start when the note sounds more than half the way to it, or when it's held a little into it. Otherwise the
end moves to the nearest line, with a rest after it. A note is never shorter than one line of the grid.

*Undo* puts the score back as it was. So does *Pull from MIDI*.

## What stays where it is

Besides the notes further off the grid than you asked, Ravel leaves a note where it is when moving it would change
what the note is:

- An articulation, technique, slur, tremolo or let ring starts or stops between where the note is written and where
  it would go. The marking would move to another note.
- It has a custom marking.

A chord moves together: if one of its notes stays, they all do. Ravel says how many notes stayed, and why.

## As MIDI

Nothing changes in the MIDI. Turn on *Differences* to see each note that plays off the grid. *Push to MIDI* then makes
the MIDI play the notes as they're now written.

## See also

- [Score and MIDI linked, four ways](link-mode.md)
