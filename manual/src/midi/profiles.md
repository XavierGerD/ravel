# MIDI profile per instrument

A MIDI profile says what each marking sends. An instrument without a profile shows its markings on the page, but sends
nothing for them. Ravel lists the instruments that have no profile, like this: *No MIDI profile: Flute, Oboe*.

You can build a profile for any sample library, or import one. Then you write in notation, and the profile sends the
switches.

| Marking | What it can send |
|---|---|
| Articulations | A keyswitch, a CC value, a program change, or a shorter note |
| Dynamics | A CC, velocity, or both, with your own value for each level from ppp to fff |
| Hairpins | A smooth ramp from one dynamic to the next |

## How

Click *Instruments* on the ribbon's Score tab to open Instrument Setup. Then open MIDI Setup. There you give each
instrument its profile. You can also make, duplicate, rename, delete, import and export profiles.

## When the MIDI is rewritten

Changes you make in Instrument Setup reach the MIDI only when you close it with *Done*, <kbd>Enter</kbd> or
<kbd>Esc</kbd>. If the changes would make some instruments' markings send something else, Ravel asks first and names
those instruments:

| Button | What it does |
|---|---|
| OK | Rewrites those instruments' MIDI through their new profiles, then closes Instrument Setup. |
| Cancel | Puts the profiles, and each instrument's choice of profile, back as they were when Instrument Setup opened. Profiles you made in it are deleted. |

If a profile plays the dynamics as velocities, the rewrite gives each note the velocity of the dynamic in force where
it starts.

If you close the editor's window while Instrument Setup is open, nothing is rewritten. Changes that would rewrite the
MIDI are put back, but profiles you made are kept.

## Markings that share a controller

Several markings can use the same CC with different values. For example, legato can be 1 and staccato 2. Each time a
marking starts or ends, the CC takes the value of the first marking still in force, in the profile's order. If no
marking is in force, it takes ord.'s value, or 0 if there's no ord.

Techniques, mutes and slurs carry on into the next item. A note's own articulations end after the item's last note.

## See also

- [A profile's settings](profile-settings.md): what a sample library needs beyond its markings
- [Score and MIDI linked, four ways](link-mode.md)
