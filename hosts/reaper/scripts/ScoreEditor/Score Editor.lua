-- @description Score Editor: notation view of the project's MIDI tracks, drawn with the Leland music font
-- @version 0.6
--
-- Shows the MIDI of the project's instrument tracks (those not hidden) as a
-- score: staves, clefs, key and time signatures, notes, rests, accidentals, beams, ties, and the
-- notation written as MIDI by each instrument's profile (slurs, dynamics, hairpins, articulations, techniques).
-- Editing writes back to the MIDI items and those CCs (Sibelius-style keys):
--   click = select note (Shift = the notes from the last one clicked to it, Ctrl = toggle), empty click = deselect + move edit cursor,
--   click a notehead of a tied note = just that piece (a note value / Delete acts on it alone),
--   click a staff between notes = select that bar (Shift+click = the bars and staves up to there;
--   Left/Right = the next bar, Shift = one bar more or less; edits apply to its notes), Esc = deselect,
--   Ctrl+C / Ctrl+X / Ctrl+V = copy / cut / paste (bars or notes, over the selected bar or note, or from a rest clicked),
--   Ctrl+Shift+B = an empty bar after the selected bar (or the edit cursor's): everything after it
--   moves a bar later, on every track, Alt+Left / Right = the selected bars (or the edit cursor's)
--   narrower / wider, their note spacing with them (Shift: finer; right-click a bar: Bar width),
--   a clef change clicked + Left / Right = moved to the previous / next note on its staff,
--   Ctrl+Shift+Down / Up = the selected chords onto the staff below / above (piano: cross-staff,
--   beamed across the staves), again the other way = back,
--   R = the selection again right after itself (bars into the next bars, a note after itself),
--   a rest clicked + Delete = the notes after it in its bar move back, closing the gap,
--   Delete = delete, Up/Down = a step of the key (Shift = semitone, Ctrl = octave), Left/Right = previous/next note,
--   2-9 = add that interval above the highest selected note (Shift = below the lowest),
--   Alt+1-7 = note value (3 = 16th, 4 = 8th, 5 = quarter, 6 = half, 7 = whole; plain 1-7 in note
--   input or with nothing selected), . = dot, Ctrl+3 / 5 / 6 / 7 = the selected notes (in note input
--   the one just entered) made a triplet / quintuplet / sextuplet / septuplet,
--   Ctrl+Shift+1-9 = of each selected chord, only that note from the top stays selected,
--   N = note input (A-G = notes, 0 = rest over what is there, click = note at the mouse, Esc = done),
--   0 on selected notes = rests in their place,
--   S = slur (CC19; a slur clicked + Delete removes it; a slur clicked shows its four control points:
--   drag them to reshape it, Shift = finer; right-click it: Reset shape), P = sustain pedal (CC64), Enter = tie / untie, H / Shift+H = crescendo / diminuendo (CC11 ramp), Ctrl+E = dynamic (CC11),
--   right-click a marking = Hide (greyed out, still in force; Ctrl+Shift+H) / Show, Delete; a box with no
--   notes in it selects the markings in it (Delete, Ctrl+Shift+H), a key / time signature clicked + Delete: gone,
--   a barline clicked: selected (drag it: the bar's width; right-click, K / Q: signatures / clef at the next bar),
--   drag a dynamic, technique or articulation onto another note to move it there,
--   Ctrl+A = select all, Ctrl+G = go to bar, Y = the play cursor to the selection, Filter tab > Delete / Hide / Show by kind,
--   T / K / Q = the tempo / time signature / clef menu of the selected bars (else the cursor's bar),
--   X = flip the selected notes' stems (a selected slur: to the other side); note menu > Stem / Beam (break, join),
--   Ctrl+Alt+2 / 1 = the selected notes into voice 2 / 1 (note input: the voice of the next notes),
--   / = a grace note (in note input: the next note typed is one, before the caret; on selected
--   notes: one a step above each),
--   hold right-click on a note = radial options (Ctrl: more options; release to apply, centre / Esc cancels),
--   quick right-click a note = articulations, techniques, mutes, vibrato, dynamics, tempo (rit., accel.,
--   a tempo, fermata, rubato: written into the tempo map; click + Delete removes one; Rubato from a
--   recorded take: the bars' tempo follows a take of them played in free time, the take's item
--   selected in REAPER); Ctrl+Z / Ctrl+Y = undo / redo, Ctrl+S = save the project.
-- View: wheel = scroll, Ctrl+wheel = zoom, Shift+wheel = scroll vertically, drag = pan,
--   Page (toolbar) = the score on A4 pages, its lines filled out by widening their bars' note spacing
--   (wheel scrolls the pages; Page setup sets staff size and default staff/group spacing),
--   trackpad pinch = zoom (macOS: through the editor's extension, reaper_ScoreEditor.dylib),
--   right-click an instrument name = key / clef, space = play/stop, + / - = zoom,
--   Ctrl+F (or the toolbar's Focus on staves) = show only the selected bars' instruments, again = all,
--   the score keeps its performance when the MIDI is changed elsewhere (the piano roll...): exact
--   lengths, small shifts, velocities; notes deleted, added or transposed there are the score's.
--   Differences (toolbar) shows the notes whose performance differs in red (with a bar where they
--   play), and the markings whose MIDI differs; Push to MIDI gives the MIDI the score's, Pull from
--   MIDI the score the MIDI's, markings included (toolbar or note menu > Playback: the selected
--   notes or bars; an instrument's menu: all of it),
--   Tempo > Record rubato = play the selected bars on a MIDI keyboard in free time: their tempo
--   follows the playing (Enter: done, Esc: cancel),
--   F = follow playback, Home = start.
-- (On macOS Ctrl here is Command, but for Ctrl+wheel, and Alt is Option.)
-- Opens as a tab in the bottom docker, or where it was last; "Open at startup" (toolbar) opens it with REAPER
-- (Scripts/__startup.lua, from the installer, registers this action; the extension does the rest).
--
-- The editor itself is REAPER's Score Editor extension (reaper_ScoreEditor.dylib on macOS, reaper_score_view.dll
-- on Windows; core/score_ffi/src/app.rs): this only opens it, or closes it when it's open, and gives it an
-- action of REAPER's to have a shortcut and a toolbar button by.

local _, _, section, cmd = reaper.get_action_context()
if reaper.ScoreCore_Run then
  reaper.ScoreCore_Run(cmd, section)
else
  reaper.ShowMessageBox("The Score Editor needs its extension (reaper_score_view.dll; on macOS reaper_ScoreEditor.dylib) in "
    .. "REAPER's UserPlugins folder, as new as this script. Install the Score Editor again, to its end, then restart REAPER.", "Score Editor", 0)
end
reaper.defer(function() end)                     -- (no undo point for running this)
