# A MIDI profile's settings

Ravel knows no instrument library by name. What a library needs beyond its markings' rules goes in its profile
file's `settings`. MIDI Setup has no controls for them, so edit the file (Duplicate, Rename, Export and Import keep
them). A profile file that has none plays as an ordinary profile.

```json
{
  "format": "ScoreEditor MIDI profile",
  "name": "My library",
  "version": 1,
  "rules": { "...": "..." },
  "settings": {
    "note_timing": true,
    "other_values": true,
    "tremolo_switch": true,
    "dynamics_from": { "plugin": "My Control", "param": 2, "to": { "0": 11, "1": 1, "2": 2, "3": "velocity" } },
    "late": { "plugin": "My Control", "param": 0, "seconds": { "65": 0.028 } },
    "given_to": { "plugin": "My Library", "before_profiles": true }
  }
}
```

| Setting | What it does | Code |
|---|---|---|
| `note_timing: true` | Slurs and let ring change the notes' lengths too: a slur's notes are joined, and let ring's are held on. | `link.rs`, `edits/retime.rs` |
| `other_values: true` | A lane's values that no marking has (drawn in the piano roll: a library's own techniques, a half pedal) are written as they are, and read back. A Shorten rule's CC is sent next to the shortened note. | `link.rs` |
| `tremolo_switch: true` | Tremolos are sent as the editor's own switch, for a plugin that plays them: CC102 = 1, 2 or 3 strokes, 4, 5 or 6 for a fingered tremolo. A fingered tremolo's second chord is written next to the switch, one pitch per controller on CC104 to 109, then a 0. The profile's tremolo rules (repeated notes, keyswitches, CCs) are then not used. | `link.rs`, `fingered.rs`, `lanes.rs` |
| `dynamics_from` | One of a plugin's parameters chooses where a track's dynamics go. `plugin` is part of the effect's identifier; `param` is its parameter number, from 0. `to` gives, for each of the parameter's values, a controller number or `"velocity"`. With a controller, every dynamics rule on the profile's own dynamics controller moves there. With `"velocity"`, the dynamics are written as the notes' velocities. A track without the plugin, or with a value not listed, plays the rules as written. If the parameter changes, the score is read again; the MIDI is rewritten at the clip's next edit. | `by_plugin.rs` |
| `late` | Instruments that sound late are played earlier. Tracks with `plugin` (or a keyboard's other hand that has it) get REAPER's track playback offset: the seconds that `seconds` gives for the value of parameter `param`. An offset set by hand is left alone. | `late.rs` |
| `given_to` | An instrument gets this profile the first time the editor sees it, if it has none yet. That happens when one of its tracks has an effect whose identifier contains `plugin`. With `before_profiles: true`, it also happens when its MIDI was written by the editor before profiles existed. In that case one of its takes has notation lanes, or a controller that only those lanes used. Each instrument is looked at once (`ScoreEditor.midi_profile_seen`). When several profiles match, the first in the profile list wins. | `by_plugin.rs`, `collect.rs` |

The lanes' own encoding (`codes.json` here) is written as a profile, but it's not one to pick.

## NotePerformer

NotePerformerBridge (in the ReaperTools repository) installs `NotePerformer.json`, which uses every setting above.
That makes NotePerformer play as it did when the profile was built into the editor:

- `note_timing`, `other_values`: the markings and lengths as before.
- `tremolo_switch`: *NotePerformer Control* plays the tremolos itself, as before, fingered ones included.
- `dynamics_from`: *NotePerformer Control*'s Dynamics source (parameter 2): CC11, CC1, CC2, or the notes' velocities.
- `late`: how late each NotePerformer instrument sounds, by *NotePerformer Control*'s Instrument (parameter 0).
- `given_to`: tracks with NotePerformer on them, and older projects' instruments, get the profile on their own.

One value is written differently: a slur drawn by hand as CC19 = 127 is sent as 1, the value the editor writes for
slurs.
