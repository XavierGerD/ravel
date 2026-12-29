# A MIDI profile's settings

Ravel doesn't know any instrument library by name. If a library needs more than its markings' rules, that goes in the
`settings` of its profile file. MIDI Setup has no controls for these settings, so you edit the file by hand.
Duplicate, Rename, Export and Import keep them. A profile file without settings plays as an ordinary profile.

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
| `note_timing: true` | Slurs and let ring also change the notes' lengths. A slur joins its notes, and let ring holds its notes on. | `link.rs`, `edits/retime.rs` |
| `other_values: true` | Lane values that no marking uses are written as they are, and read back. These are values drawn in the piano roll, such as a library's own techniques or a half pedal. A Shorten rule's CC is sent next to the shortened note. | `link.rs` |
| `tremolo_switch: true` | Tremolos are sent as the editor's own switch, for a plugin that plays them. CC102 is 1, 2 or 3 for that many strokes, and 4, 5 or 6 for a fingered tremolo. The second chord of a fingered tremolo is written next to the switch: one pitch per controller on CC104 to 109, then a 0. The profile's tremolo rules (repeated notes, keyswitches, CCs) are then not used. | `link.rs`, `fingered.rs`, `lanes.rs` |
| `dynamics_from` | A plugin's parameter chooses where a track's dynamics go. `plugin` is part of the effect's identifier. `param` is its parameter number, counted from 0. `to` gives a controller number or `"velocity"` for each of the parameter's values. With a controller, every dynamics rule on the profile's own dynamics controller moves to that controller. With `"velocity"`, the dynamics become the notes' velocities. A track without the plugin, or with a value that isn't listed, plays the rules as written. When the parameter changes, the editor reads the score again. It rewrites the MIDI at the clip's next edit. | `by_plugin.rs` |
| `late` | Instruments that sound late are played earlier. The editor sets REAPER's track playback offset on tracks with `plugin`, and on a keyboard's other hand if that hand has it. The offset is the seconds that `seconds` gives for the value of parameter `param`. An offset you set by hand is left alone. | `late.rs` |
| `given_to` | An instrument with no profile gets this one the first time the editor sees it. That happens when one of its tracks has an effect whose identifier contains `plugin`. With `before_profiles: true`, it also happens when the editor wrote the instrument's MIDI before profiles existed. In that case, one of its takes has notation lanes, or a controller that only those lanes used. The editor looks at each instrument once (`ScoreEditor.midi_profile_seen`). If several profiles match, the first in the profile list wins. | `by_plugin.rs`, `collect.rs` |

The lanes' own encoding, `codes.json` in this folder, is written as a profile. It isn't one to pick.

## NotePerformer

NotePerformerBridge, in the ReaperTools repository, installs `NotePerformer.json`. That profile uses every setting
above, so NotePerformer plays as it did when its profile was built into the editor:

- `note_timing`, `other_values`: the markings and lengths work as before.
- `tremolo_switch`: *NotePerformer Control* plays the tremolos itself, fingered ones included, as before.
- `dynamics_from`: *NotePerformer Control*'s Dynamics source (parameter 2) sends the dynamics to CC11, CC1, CC2 or the
  notes' velocities.
- `late`: *NotePerformer Control*'s Instrument (parameter 0) sets how late each NotePerformer instrument sounds.
- `given_to`: tracks with NotePerformer on them get the profile automatically, and so do older projects' instruments.

One value is written differently. A slur drawn by hand as CC19 = 127 is sent as 1, which is the value the editor
writes for slurs.
