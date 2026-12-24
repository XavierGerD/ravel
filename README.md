# Ravel

Score edits in MuseScore, played in a DAW: notes, slurs, articulations, dynamics and techniques
turned into MIDI through per-instrument profiles (keyswitches, CCs, program changes, velocity).

The MuseScore side is a small extension; the score format, the rules engine and the sync logic
know nothing about any DAW; each DAW gets a thin adapter. First outputs: Standard MIDI Files and
REAPER.

Nothing is built yet. See [PLAN.md](PLAN.md).
