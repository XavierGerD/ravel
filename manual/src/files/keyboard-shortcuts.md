# Keyboard shortcuts throughout

<!-- Written from core/score_core/src/shortcuts.rs, by RAVEL_WRITE_MANUAL=1 cargo test -p score_core shortcuts: change the table, not this page. -->

This page lists every key the score answers to, grouped by what it's for. When you open it from Ravel, it names the keys the way your system does. It also shows the shortcut you set for Ravel in REAPER.

Dialogs, the radial menu, Instrument Setup and text fields have keys of their own. This page doesn't list them.

## Opening the editor

| Keys | What it does | When |
|---|---|---|
| <kbd data-key="toggle">None set</kbd> | Opens or closes the Score Editor | In REAPER: set it with *Shortcut* on the View tab |

## Note input

| Keys | What it does | When |
|---|---|---|
| <kbd data-key="start_input">N</kbd> | Starts note input at the selection |  |
| <kbd data-key="end_input">N, Esc</kbd> | Ends note input | In note input |
| <kbd data-key="letter">A–G</kbd> | Enters that note | In note input |
| <kbd data-key="start_letter">A–G</kbd> | Starts note input there, with that note | Notes selected |
| <kbd data-key="duration">1–7</kbd> | The value of the notes entered next: 1 a 64th, 2 a 32nd, 3 a 16th, 4 an eighth, 5 a quarter, 6 a half, 7 a whole | In note input |
| <kbd data-key="duration_start">1–7</kbd> | Starts note input with that value | Nothing selected |
| <kbd data-key="rest">0</kbd> | Enters a rest | In note input |
| <kbd data-key="dot_cycle">.</kbd> | A dot on the notes entered next; again, two; again, none | In note input |
| <kbd data-key="grace_next">/</kbd> | The next note entered is a grace note | In note input |
| <kbd data-key="input_voice">Ctrl+Alt+1, Ctrl+Alt+2</kbd> | The notes entered next go in voice 1 or 2 | In note input |
| <kbd data-key="caret">Left, Right</kbd> | Moves where the next note goes | In note input |

## Selected notes

| Keys | What it does | When |
|---|---|---|
| <kbd data-key="value">Alt+1–7</kbd> | Gives the selected notes that value | Notes selected |
| <kbd data-key="dot_notes">.</kbd> | Dots the selected notes | Notes selected |
| <kbd data-key="tuplet">Ctrl+3, Ctrl+5, Ctrl+6, Ctrl+7</kbd> | Makes the selected notes a tuplet of 3, 5, 6 or 7 | Notes selected |
| <kbd data-key="tie">Enter</kbd> | Ties the selected notes to the next | Notes selected |
| <kbd data-key="steps">Up, Down</kbd> | Moves the selected notes a step up or down, in the key | Notes selected |
| <kbd data-key="transpose">Shift+Up, Shift+Down</kbd> | Transposes the selected notes a semitone up or down | Notes selected |
| <kbd data-key="transpose_octave">Ctrl+Up, Ctrl+Down</kbd> | Transposes the selected notes an octave up or down | Notes selected |
| <kbd data-key="interval">2–9</kbd> | Adds a note that interval above each selected chord: 2 a second ... 8 an octave | Notes selected |
| <kbd data-key="interval_below">Shift+2–9</kbd> | Adds a note that interval below each selected chord | Notes selected |
| <kbd data-key="keep_chord_note">Ctrl+Shift+1–9</kbd> | Keeps only that note of each selected chord selected, counted from the top | Notes selected |
| <kbd data-key="set_voice">Ctrl+Alt+1, Ctrl+Alt+2</kbd> | Puts the selected notes in voice 1 or 2 | Notes selected |
| <kbd data-key="cross">Ctrl+Shift+Down, Ctrl+Shift+Up</kbd> | Crosses the selected notes to the staff below or above | Notes selected |
| <kbd data-key="flip_stems">X</kbd> | Turns the selected notes' stems over | Notes selected |
| <kbd data-key="add_grace">/</kbd> | Adds a grace note before the selected note | Notes selected |
| <kbd data-key="delete_notes">Delete, 0</kbd> | Deletes the selected notes | Notes selected |

## Markings

| Keys | What it does | When |
|---|---|---|
| <kbd data-key="slur">S</kbd> | Slurs the selected notes |  |
| <kbd data-key="crescendo">H</kbd> | A crescendo under the selected notes |  |
| <kbd data-key="decrescendo">Shift+H</kbd> | A decrescendo under the selected notes |  |
| <kbd data-key="dynamics_menu">Ctrl+E</kbd> | A dynamic for the selected notes, from a menu |  |
| <kbd data-key="pedal">P</kbd> | The pedal down over the selected notes, or up again where they all have it | Notes selected |
| <kbd data-key="lyric_start">Ctrl+L</kbd> | Types lyrics from the selected note | Notes selected |
| <kbd data-key="flip_slur">X</kbd> | Turns the selected slur over | A slur selected |
| <kbd data-key="flip_articulations">X</kbd> | Turns the selected note's articulations over | A note's articulation selected |
| <kbd data-key="move_clef">Left, Right</kbd> | Moves the selected clef to the note before or after | A clef selected |
| <kbd data-key="move_rest">Up, Down</kbd> | Moves the selected rest up or down a line or a space | A rest selected |
| <kbd data-key="hide_mark">Ctrl+Shift+H</kbd> | Hides the selected marking, or shows it again | A marking selected |
| <kbd data-key="hide_marks">Ctrl+Shift+H</kbd> | Hides the boxed markings, or shows them again | Markings boxed |
| <kbd data-key="delete_mark">Delete</kbd> | Deletes the selected marking | A marking selected |
| <kbd data-key="delete_marks">Delete</kbd> | Deletes the boxed markings | Markings boxed |

## Bars

| Keys | What it does | When |
|---|---|---|
| <kbd data-key="time">T</kbd> | The time signature menu of the bar after the selected barline, else of the selected note's bar or the edit cursor's |  |
| <kbd data-key="key">K</kbd> | The key signature menu of the bar after the selected barline, else of the selected note's bar or the edit cursor's |  |
| <kbd data-key="clef">Q</kbd> | The clef menu, at the selected note or the selected bars' start |  |
| <kbd data-key="insert_bar">Ctrl+Shift+B</kbd> | An empty bar after the selected bars, else after the edit cursor's |  |
| <kbd data-key="move_passage">Left, Right</kbd> | Moves the selected bars a bar on; with Shift, only their end | Bars selected |
| <kbd data-key="resize">Alt+Left, Alt+Right</kbd> | Makes the selected bars, else the edit cursor's, narrower or wider; with Shift, finer | Bars selected |
| <kbd data-key="delete_break">Delete</kbd> | Takes out the selected system or page break | A system or page break selected |

## Selection and clipboard

| Keys | What it does | When |
|---|---|---|
| <kbd data-key="select_all">Ctrl+A</kbd> | Selects every bar of every staff |  |
| <kbd data-key="deselect">Esc</kbd> | Selects nothing |  |
| <kbd data-key="move_selection">Left, Right</kbd> | Selects the note before or after | Notes selected |
| <kbd data-key="copy">Ctrl+C</kbd> | Copies the selection |  |
| <kbd data-key="cut">Ctrl+X</kbd> | Cuts the selection |  |
| <kbd data-key="paste">Ctrl+V</kbd> | Pastes over the selected bar, note or rest |  |
| <kbd data-key="repeat">R</kbd> | Repeats the selection after itself |  |
| <kbd data-key="cursor_to_selection">Y</kbd> | The edit cursor to the selection's start (while playing, playback jumps there) |  |

## View

| Keys | What it does | When |
|---|---|---|
| <kbd data-key="play">Space</kbd> | Plays or stops |  |
| <kbd data-key="follow">F</kbd> | Follows playback, or stops following it | Nothing selected |
| <kbd data-key="zoom_in">+, =</kbd> | Zooms in |  |
| <kbd data-key="zoom_out">-</kbd> | Zooms out |  |
| <kbd data-key="scroll">Left, Right, Up, Down</kbd> | Scrolls the pages | Nothing selected |
| <kbd data-key="scroll_home">Home</kbd> | Scrolls back to the start |  |
| <kbd data-key="focus">Ctrl+F</kbd> | Focuses on the staves with something selected, or shows them all again |  |
| <kbd data-key="go_to_bar">Ctrl+G</kbd> | Goes to a bar |  |

## The editor

| Keys | What it does | When |
|---|---|---|
| <kbd data-key="undo">Ctrl+Z</kbd> | Undoes |  |
| <kbd data-key="redo">Ctrl+Y</kbd> | Redoes |  |
| <kbd data-key="save">Ctrl+S</kbd> | Saves |  |

## Rubato and messages

| Keys | What it does | When |
|---|---|---|
| <kbd data-key="rubato_finish">Enter</kbd> | Ends recording rubato, and applies it | Recording rubato |
| <kbd data-key="rubato_cancel">Esc</kbd> | Ends recording rubato, without it | Recording rubato |
| <kbd data-key="rubato_keep">Enter, Esc</kbd> | Keeps the rubato recorded | Recorded rubato shown |
| <kbd data-key="said_yes">Enter</kbd> | OK, or yes to its question | A message shown |
| <kbd data-key="said_no">Esc</kbd> | No to its question | A message shown |
