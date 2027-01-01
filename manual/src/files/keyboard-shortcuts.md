# Keyboard shortcuts throughout

<!-- Written from core/score_core/src/shortcuts.rs, by RAVEL_WRITE_MANUAL=1 cargo test -p score_core shortcuts: change the table, not this page. -->

This page lists every key the score answers to, grouped by what it's for. When you open it from Ravel, it names the keys the way your system does, and shows the keys you changed. It also shows the shortcut you set for Ravel in REAPER.

To change a key, click *Settings* on the View tab, then *Shortcuts...*. Click the key, then press the new one. Ranges such as A–G can't be changed.

Dialogs, the radial menu, Instrument Setup and text fields have keys of their own. This page doesn't list them.

## Opening the editor

| Keys | Action | When |
|---|---|---|
| <kbd data-key="toggle">None set</kbd> | Open or close the editor | In REAPER: set it in *Settings*, then *Shortcuts...* |

## Note input

| Keys | Action | When |
|---|---|---|
| <kbd data-key="start_input">N</kbd> | Start note input |  |
| <kbd data-key="end_input">N, Esc</kbd> | End note input | In note input |
| <kbd data-key="letter">A–G</kbd> | Enter a note | In note input |
| <kbd data-key="start_letter">A–G</kbd> | Start note input with a note | Notes selected |
| <kbd data-key="duration">1–7</kbd> | Set the note value: 1 64th, 2 32nd, 3 16th, 4 eighth, 5 quarter, 6 half, 7 whole | In note input |
| <kbd data-key="duration_start">1–7</kbd> | Start note input with a note value | Nothing selected |
| <kbd data-key="rest">0</kbd> | Enter a rest | In note input |
| <kbd data-key="dot_cycle">.</kbd> | Cycle the dots | In note input |
| <kbd data-key="grace_next">/</kbd> | Make the next note a grace note | In note input |
| <kbd data-key="input_voice">Ctrl+Alt+1, Ctrl+Alt+2</kbd> | Switch to voice 1 or 2 | In note input |
| <kbd data-key="caret">Left, Right</kbd> | Move the input position | In note input |

## Selected notes

| Keys | Action | When |
|---|---|---|
| <kbd data-key="value">Alt+1–7</kbd> | Set the note value | Notes selected |
| <kbd data-key="dot_notes">.</kbd> | Dot | Notes selected |
| <kbd data-key="tuplet">Ctrl+3, Ctrl+5, Ctrl+6, Ctrl+7</kbd> | Make a tuplet | Notes selected |
| <kbd data-key="tie">Enter</kbd> | Tie | Notes selected |
| <kbd data-key="steps">Up, Down</kbd> | Move a step | Notes selected |
| <kbd data-key="transpose">Shift+Up, Shift+Down</kbd> | Transpose a semitone | Notes selected |
| <kbd data-key="transpose_octave">Ctrl+Up, Ctrl+Down</kbd> | Transpose an octave | Notes selected |
| <kbd data-key="interval">2–9</kbd> | Add an interval above (2 a second ... 8 an octave) | Notes selected |
| <kbd data-key="interval_below">Shift+2–9</kbd> | Add an interval below | Notes selected |
| <kbd data-key="keep_chord_note">Ctrl+Shift+1–9</kbd> | Select one note of each chord (from the top) | Notes selected |
| <kbd data-key="set_voice">Ctrl+Alt+1, Ctrl+Alt+2</kbd> | Move to voice 1 or 2 | Notes selected |
| <kbd data-key="cross">Ctrl+Shift+Down, Ctrl+Shift+Up</kbd> | Cross to the staff below or above | Notes selected |
| <kbd data-key="flip_stems">X</kbd> | Flip stems | Notes selected |
| <kbd data-key="add_grace">/</kbd> | Add a grace note | Notes selected |
| <kbd data-key="delete_notes">Delete, 0</kbd> | Delete | Notes selected |

## Markings

| Keys | Action | When |
|---|---|---|
| <kbd data-key="slur">S</kbd> | Slur |  |
| <kbd data-key="crescendo">H</kbd> | Add a crescendo |  |
| <kbd data-key="decrescendo">Shift+H</kbd> | Add a decrescendo |  |
| <kbd data-key="dynamics_menu">Ctrl+E</kbd> | Add a dynamic |  |
| <kbd data-key="pedal">P</kbd> | Pedal down or up | Notes selected |
| <kbd data-key="lyric_start">Ctrl+L</kbd> | Type lyrics | Notes selected |
| <kbd data-key="flip_slur">X</kbd> | Flip | Slur selected |
| <kbd data-key="flip_tie">X</kbd> | Flip | Tie selected |
| <kbd data-key="flip_articulations">X</kbd> | Flip | Articulation selected |
| <kbd data-key="move_clef">Left, Right</kbd> | Move | Clef selected |
| <kbd data-key="move_rest">Up, Down</kbd> | Move | Rest selected |
| <kbd data-key="rest_value">1–7</kbd> | Set the rest's value | Rest selected |
| <kbd data-key="dot_rest">.</kbd> | Dot the rest | Rest selected |
| <kbd data-key="hide_mark">Ctrl+Shift+H</kbd> | Hide or show | Marking selected |
| <kbd data-key="hide_marks">Ctrl+Shift+H</kbd> | Hide or show | Markings boxed |
| <kbd data-key="delete_mark">Delete</kbd> | Delete | Marking selected |
| <kbd data-key="delete_marks">Delete</kbd> | Delete | Markings boxed |

## Bars

| Keys | Action | When |
|---|---|---|
| <kbd data-key="time">T</kbd> | Change the time signature |  |
| <kbd data-key="key">K</kbd> | Change the key signature |  |
| <kbd data-key="clef">Q</kbd> | Change the clef |  |
| <kbd data-key="insert_bar">Ctrl+Shift+B</kbd> | Insert a bar |  |
| <kbd data-key="move_passage">Left, Right</kbd> | Move; with Shift, only the end | Bars selected |
| <kbd data-key="resize">Alt+Left, Alt+Right</kbd> | Narrow or widen; with Shift, finer | Bars selected |
| <kbd data-key="delete_break">Delete</kbd> | Delete | Break selected |

## Selection and clipboard

| Keys | Action | When |
|---|---|---|
| <kbd data-key="select_all">Ctrl+A</kbd> | Select all |  |
| <kbd data-key="select_system">Ctrl+Shift+A</kbd> | Select the entire system | Bars selected |
| <kbd data-key="select_page">Ctrl+Alt+A</kbd> | Select the entire page | Bars selected |
| <kbd data-key="select_instrument">Ctrl+Alt+Shift+A</kbd> | Select every bar of the instrument | Bars selected |
| <kbd data-key="deselect">Esc</kbd> | Deselect |  |
| <kbd data-key="move_selection">Left, Right</kbd> | Select the previous or next note | Notes selected |
| <kbd data-key="copy">Ctrl+C</kbd> | Copy |  |
| <kbd data-key="cut">Ctrl+X</kbd> | Cut |  |
| <kbd data-key="paste">Ctrl+V</kbd> | Paste |  |
| <kbd data-key="repeat">R</kbd> | Repeat |  |
| <kbd data-key="cursor_to_selection">Y</kbd> | Move the edit cursor to the selection |  |

## View

| Keys | Action | When |
|---|---|---|
| <kbd data-key="play">Space</kbd> | Play or stop |  |
| <kbd data-key="follow">F</kbd> | Follow playback | Nothing selected |
| <kbd data-key="zoom_in">+, =</kbd> | Zoom in |  |
| <kbd data-key="zoom_out">-</kbd> | Zoom out |  |
| <kbd data-key="scroll">Left, Right, Up, Down</kbd> | Scroll | Nothing selected |
| <kbd data-key="scroll_home">Home</kbd> | Scroll to the start |  |
| <kbd data-key="focus">Ctrl+F</kbd> | Focus on the selected staves |  |
| <kbd data-key="go_to_bar">Ctrl+G</kbd> | Go to a bar |  |

## The editor

| Keys | Action | When |
|---|---|---|
| <kbd data-key="undo">Ctrl+Z</kbd> | Undo |  |
| <kbd data-key="redo">Ctrl+Y</kbd> | Redo |  |
| <kbd data-key="save">Ctrl+S</kbd> | Save |  |

## Rubato and messages

| Keys | Action | When |
|---|---|---|
| <kbd data-key="rubato_finish">Enter</kbd> | Apply the rubato | Recording rubato |
| <kbd data-key="rubato_cancel">Esc</kbd> | Discard the rubato | Recording rubato |
| <kbd data-key="rubato_keep">Enter, Esc</kbd> | Keep the rubato | Rubato recorded |
| <kbd data-key="said_yes">Enter</kbd> | OK, or Yes | Message shown |
| <kbd data-key="said_no">Esc</kbd> | No | Message shown |
