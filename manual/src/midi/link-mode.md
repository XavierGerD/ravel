# Score and MIDI linked, four ways

The Link mode decides which way edits travel between the score and the MIDI. With it, a loose performance can play
under a clean score.

| Mode | What happens |
|---|---|
| Off | Edits stay where you make them. Added, deleted and re-pitched notes still carry over. Timing, velocity and markings don't. |
| Push (score to MIDI) | Edits to the score go to the MIDI. Edits to the MIDI stay in the MIDI. |
| Pull (MIDI to score) | Edits to the MIDI show up in the score. Markings you add to the score stay in the score. |
| Bidirectional | Edits go both ways. |

Bidirectional is the default. Ravel remembers the mode you choose.

## How

1. Click the Link label in the ribbon. It shows the current mode, such as *Link: Bidirectional*, next to a coloured
   dot.
2. Choose a mode from the menu.

## See also

- Push or pull a passage: lines up a few bars in one direction, in any mode
- [MIDI profile per instrument](profiles.md): what the markings send
