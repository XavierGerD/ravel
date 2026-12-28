# MIDI profile per instrument

A MIDI profile says what each marking sends. Until an instrument has one, its markings stay on the page and send
nothing, and Ravel says which instruments have none: *No MIDI profile: Flute, Oboe*. Build a profile for any sample
library, or import one, then write music in notation and let the profile handle the switching.

| Marking | What it can send |
|---|---|
| Articulations | A keyswitch, a CC value, a program change, or a shorter note |
| Dynamics | A CC, velocity, or both, with your own value for each level from ppp to fff |
| Hairpins | A smooth ramp between the two dynamics |

## How

Open Instrument Setup (*Instruments* in the ribbon's Score tab), then MIDI Setup. There you give each instrument its
profile, and make, duplicate, rename, delete, import and export profiles.

## Markings that share a controller

Several markings can share one CC with different values, such as legato 1 and staccato 2. Wherever a marking starts or
ends, that CC gets the value of the first marking still in force, in the profile's order, else ord.'s value, else 0.

Techniques, mutes and slurs carry on into the next item. A note's own articulations end after an item's last note.

## See also

- [A profile's settings](profile-settings.md), for what a sample library needs beyond its markings
- [Score and MIDI linked, four ways](link-mode.md)
