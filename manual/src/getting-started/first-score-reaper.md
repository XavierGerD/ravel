# Your first score in REAPER

This walkthrough takes you from an empty REAPER project to a page with a title, instruments and notes. Ravel's tabs,
buttons and menu items are in italics. Keys are named the way your system names them.

## Open Ravel

On macOS and Linux, Ravel opens when REAPER starts. Ravel's button is at the end of REAPER's main toolbar. Click it to
open or close Ravel: <img src="images/toolbar-button.png" width="30" height="30" alt="Ravel's icon" style="vertical-align: middle">

*Settings* on the View tab of Ravel's ribbon has more options:

- *Open at startup* opens Ravel every time REAPER starts.
- *Button in REAPER's main toolbar* adds Ravel's button to REAPER's main toolbar, or removes it.
- *Shortcuts...* lists Ravel's keys. Its first row sets a key that opens and closes Ravel. Right now it's
  <kbd data-key="toggle">None set</kbd>.

To dock Ravel in REAPER's window, click *Dock* on the View tab. Click it again to float Ravel.

## Make the tracks

Each REAPER track is an instrument and gets its own staff, even when it's empty. Folder tracks aren't instruments.
They hold instruments. The staves follow REAPER's track order. To reorder the staves, drag the tracks in REAPER.

1. In REAPER, insert a track for each instrument (*Track* > *Insert new track*).
2. Name each one after its instrument: *Flute*, *Clarinet in Bb*, *Piano*, *Violin*, *Cello*.

The track's name sets the clef, the transposition and the abbreviation. For example, *Clarinet in Bb* is written a
tone higher than it sounds. *Cello* gets a bass clef, and *Piano* gets a grand staff. If Ravel doesn't know a name, it
picks the clef that suits the notes.

## Check the instruments

Click *Instruments* on the Score tab to open Instrument Setup. It has a row for each track.

![The Score tab of the ribbon: Title, Instruments, Dictionary and the rest](images/score-tab.png)

![Instrument Setup: a row for each instrument, with its clef, transposition and MIDI profile](images/instrument-setup.png)

Click a setting to change it:

| Column | What it does |
|---|---|
| Shown | Hides the instrument from the score, or shows it again. |
| Instrument | Renames the instrument and its REAPER track. |
| Abbreviation | The short name used on every line after the first. |
| Clef | The clef, or a grand staff. |
| Transposition | How far the written notes are from what the instrument plays. |
| MIDI Setup | The MIDI profile the instrument plays by (see below). |

A `*` marks a setting you changed from the one the name chose. Click *Done* to close the table.

## Grand staves

A keyboard instrument gets a grand staff: two staves braced as one instrument. The name is enough for *Piano*,
*Harp*, *Organ*, *Harpsichord*, *Celesta*, *Marimba*, *Accordion* and *Keyboard*. You can give any other instrument a
grand staff too:

- In Instrument Setup, click its clef and choose *Grand staff (piano)*.
- Or right-click its name on the page and choose *Clef* > *Grand staff (piano)*.

Each staff of a grand staff has its own clef. Right-click the instrument's name and choose *Clef (upper staff)* or
*Clef (lower staff)*. To go back to one staff, choose *One staff (automatic clef)*.

Each hand can also have its own track. Put the two tracks in a folder named after the instrument, such as *Piano*.
Ravel shows the folder as one instrument with a staff for each hand. To split a grand staff on one track into two
tracks, right-click its name and choose *Split into R.H. and L.H. tracks (in a folder)*.

## Brackets and braces

REAPER's folders make the brackets. Put two or more instruments in a folder, and Ravel brackets them and joins their
barlines. In this example, the woodwinds are in one folder and the strings in another:

<img src="images/brackets.png" width="400" alt="The woodwinds and the strings, each bracketed by their folder, with the piano's grand staff between them">

Instrument Setup indents the instruments that are in a folder:

![Instrument Setup with the instruments in folders indented](images/folders-setup.png)

A brace joins two tracks into one instrument with one name, such as a harp written on two tracks. To add a brace,
right-click the first instrument's name and choose *Group with the next instrument (brace)*. To remove it, choose
*Ungroup (remove the brace)* from the same menu.

## Give the instruments their MIDI

REAPER plays each track through its instrument plugin, as usual. Add your virtual instruments to the tracks in REAPER.

Ravel gives each instrument a MIDI profile. The profile says what each marking sends: a keyswitch, a CC, a program
change or a velocity. Until an instrument has a profile, its markings only appear on the page. They send nothing.

1. In Instrument Setup, click the instrument's *MIDI Setup* cell. MIDI Setup opens for that instrument.
2. Pick a profile from *Profile*. Built-in profiles are marked *(built in)*. Choose *New profile...* to make your own,
   or *Import...* to load one made elsewhere.
3. Click a marking's *Type* and *MIDI* to set what it sends.

<img src="images/midi-setup.png" width="480" alt="MIDI Setup for the flute, with no profile yet">

The MIDI changes when you close Instrument Setup. If an instrument's MIDI would be rewritten, Ravel asks first. See
[When the MIDI is rewritten](../midi/profiles.md#when-the-midi-is-rewritten).

The Link label at the top of the ribbon decides which way edits travel between the score and the MIDI. See
[Score and MIDI linked, four ways](../midi/link-mode.md).

## Title, subtitle and composer

1. Click *Title* on the Score tab.
2. Fill in the *Title*, *Subtitle*, *Composer* and *Lyricist* fields you need. Press <kbd>Tab</kbd> to move to the
   next field.
3. Press <kbd>Enter</kbd> or click *OK*.

![The title and credits dialog](images/title-dialog.png)

Ravel prints them at the top of the first page:

![The first page with its title, subtitle and composer](images/title.png)

## Bars

The score is as long as the music. It ends with the last MIDI item or note. An empty project shows one bar.

- To start with empty bars, draw an empty MIDI item in REAPER that's as long as the piece.
- To add a bar, select a bar and press <kbd data-key="insert_bar">Ctrl+Shift+B</kbd>. Ravel inserts an empty bar after
  it on every instrument. Everything after it moves along.

If you type notes past the end of an item, the item gets longer. If you type notes on a track with no item, Ravel
creates one.

## Time and key signatures

To add a time signature:

1. Select a bar by clicking an empty part of it, or select a note in it.
2. Press <kbd data-key="time">T</kbd> and choose a time signature, such as *3/4*. For any other, such as 7/8, choose
   *Other...*.

For 4/4 drawn as C, choose *Common time (C)*. For 2/2 drawn as ¢, choose *Cut time (alla breve)*. In *Other...* you
can also type C or C|. Choose *4/4* or *2/2* to show the numbers again.

To add a key signature:

1. Select a bar or a note in it, as for a time signature.
2. Press <kbd data-key="key">K</kbd> and choose a key, such as *G major / E minor*.

To take a key change out, choose *Remove this key change* from the same menu. A bar's right-click menu has the same
choices, under *Key signature at bar 1* for the first bar.

You can also right-click a barline to set either signature for the bar after it. An instrument can have its own key,
too. Right-click its name and choose *Key signature*.

![The score in 3/4 and G major](images/signatures.png)

## Notes

1. Click an empty part of a bar to select it.
2. Press <kbd data-key="start_input">N</kbd>. A caret shows where the next note will go.
3. Choose a note value with the number keys. Then type the notes by letter, <kbd data-key="letter">A–G</kbd>. Each
   note goes to the octave closest to the note before it.
4. To stop entering notes, press either of <kbd data-key="end_input">N, Esc</kbd>.

| Key | What it does |
|---|---|
| <kbd data-key="duration">1–7</kbd> | Picks a 64th, 32nd, 16th, eighth, quarter, half or whole note |
| <kbd data-key="dot_cycle">.</kbd> | Dots the next note. Press it twice for a double dot. |
| <kbd data-key="rest">0</kbd> | Enters a rest |
| <kbd data-key="steps">Up, Down</kbd> | Moves the selected notes a step up or down |
| <kbd data-key="transpose">Shift+Up, Shift+Down</kbd> | Moves them a semitone |
| <kbd data-key="transpose_octave">Ctrl+Up, Ctrl+Down</kbd> | Moves them an octave |
| <kbd data-key="tie">Enter</kbd> | Ties the selected notes to the next ones |

The palette on the left has the same values, rests, dots and accidentals. You can click them instead.

In note input, you can also click on a staff to put the note under the mouse there. Click the palette's rest to place
rests the same way. The note under the mouse turns into a rest of the value you picked. Click the rest again to go back
to notes. If no notes are selected, the rest also starts note input. If notes are selected, it turns them into rests.

Ravel works out how to write rests on its own, grouped to show the beat. To write a rest another way, click it and
pick a value in the palette, or press <kbd data-key="rest_value">1–7</kbd> or <kbd data-key="dot_rest">.</kbd>. A
shorter value leaves the rest of the gap to Ravel. A longer one replaces the notes it covers in the rest's voice, but
can't run past the end of the bar. Ravel keeps the value you chose until you change it again or delete the rest.

![Notes typed by letter, the caret after the last one](images/notes.png)

## The radial menu

Hold the right mouse button on a note. A ring of choices opens around it. Move toward a group to fan out its choices,
then let go on the one you want. Let go on the group itself to get its usual choice, such as staccato or a quarter
note. To cancel, let go away from the menu.

<img src="images/radial.png" width="550" alt="The radial menu, its note values fanned out, a quarter note under the mouse">

The first ring holds the choices you'll use most: note value, articulation, accidentals, dynamic, technique, stem and
a clef from that note. Two more rings open if you hold a modifier key as you press the button. On macOS, use Command
instead of Ctrl.

- <kbd>Ctrl</kbd>: expression, text and playback, such as trills, slurs, hairpins, pedal and vibrato.
- <kbd>Shift</kbd>: the note's structure, such as ties, beams, voices, 8va, respelling and deleting.

<img src="images/radial-pages.png" width="380" alt="The Ctrl ring and the Shift ring">

The middle of the ring shows which ring is open. To use an ordinary menu instead, turn off *Radial menu* on the View
tab.

## See also

- [Installing](installing.md)
- [MIDI profile per instrument](../midi/profiles.md)
- [Keyboard shortcuts throughout](../files/keyboard-shortcuts.md): every key and when it works
- [Score and MIDI linked, four ways](../midi/link-mode.md)
