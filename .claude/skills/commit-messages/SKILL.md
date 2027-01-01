---
name: commit-messages
description: How to write a commit's subject line and description in plain, readable English. Use whenever writing or amending a commit message, squashing commits, or writing a PR title and description from a commit.
---

# Writing commit messages

A commit message is read later by someone scanning `git log` or trying to work out why a line of code is the way it is. Write it for that person: plain sentences, the change first, then what they need to understand it.

## The subject line

- Make the kind of change obvious from the first word. Write the subject in the past tense and start it with one of these:
  - **Added** for a new feature: "Added a quantize feature that rewrites score notes without changing the MIDI".
  - **Fixed** for a bug fix. Say what was wrong: "Fixed Left and Right jumping to another voice at a gap".
  - **Changed** for different behaviour that is neither new nor a fix: "Changed Page setup to hold the bar numbers setting".
  - **Removed** for something taken out: "Removed the Infer key button".
  - For work users don't see, use the plain verb that fits, such as "Ported…", "Updated…", "Sped up…" or "Bumped…".
- Don't use the "Area: detail" format. Write "Changed Page setup to hold the bar numbers setting", not "Page setup: where the bar numbers are shown, picked there". If the area matters, work it into the sentence.
- Name the feature or the bug in ordinary words, the way you'd say it to someone. "Added a way to flip a tie with X", not "Ties: picked with a click, flipped with X".
- Keep it to one line, under about 80 characters. No period at the end.
- One subject, one change. If the subject needs "and" to cover two unrelated things, it's probably two commits.

## The description

Leave a blank line after the subject, then wrap the body at about 72 columns.

1. Start with what changed, as a user or a developer would notice it. If it fixes a bug, say what went wrong before in a sentence or two.
2. Then say why, if the reason isn't obvious from the change itself.
3. Add anything the reader can't get from the diff: a limit, a case that still behaves the old way, a measurement, a follow-up that was left out on purpose.

Write full sentences with a subject and a verb. Don't chain clauses with commas and semicolons to save words; split them into sentences. "Dragged again, from the room it has; narrower, down to what the note before needs" is hard to read. "Dragging it again starts from the current spacing. It can be made narrower, but no narrower than the previous note needs" says the same thing plainly.

Keep it as short as the change allows. A one-line fix can have a one-line body or none. Don't narrate the diff file by file; name files and functions only when the reader will need to find them.

Keep every number, name and path exactly as it is, including measurements, test names, setting keys such as `note_space` and file paths. Plain style changes the sentences around them, never the facts.

End with the trailers the session asks for (such as `Co-Authored-By:`), after a blank line.

## Patterns to avoid

These come from the humanizer skill (github.com/blader/humanizer), cut down to what shows up in commit messages.

- **Inflated importance.** No "significantly improves", "robust", "crucial", "comprehensive", "seamless". Say what changed and, if you have one, give the number.
- **Staged openings.** No "This commit…", "This change introduces…", "Here's the fix". Start with the change itself.
- **Invented contrasts.** Avoid "not X but Y" unless someone really expected X.
- **Padding lists.** Don't round a list up to three items. List what changed, however many things that is.
- **Dashes as glue.** Don't join clauses with dashes. Use a period or a word like "because" or "so".
- **Stacked hedges.** "Could potentially" is one hedge too many. If the change is certain, say it plainly. Keep a hedge only when something really is uncertain, such as "untested on Windows".
- **"Serves as", "features", "boasts".** Use "is" and "has".
- **-ing tails.** Cut phrases like "…, ensuring a smoother experience" or "…, reflecting the new design". If there's a real consequence, state it as its own sentence.
- **Closing verdicts.** No final line like "This makes editing much more intuitive." End on the last fact.
- **Decoration.** No bold, emoji or headings in a commit body. A short list with hyphens is fine when there are several separate changes.
- **Vague passives.** Name who or what does the thing when it helps: "The palette's rest button now turns rests on and off", not "Rests are now toggled".
- **Chat leftovers.** No "I", "we decided", "as requested", and nothing about the conversation that produced the commit.

## Before you commit

Read the message through once as a stranger would. Check that:

- the subject starts with Added, Fixed, Changed, Removed or another past-tense verb that says what kind of change it is,
- the subject is a plain sentence with no "Area:" prefix,
- each sentence in the body has a subject and a verb,
- every number, name and path matches the diff,
- nothing from the list above slipped in.

## Example

Before:

```
Palette: a dot on notes selected isn't kept for the next ones

Dotting the selected notes (the palette's dot or double dot, the dot
key) no longer leaves the value and dots being entered changed: the
dot's button isn't lit after it and what's entered next isn't dotted.
With nothing selected the dot is still for what's entered next. A tied
note's dots go on from the value its pieces make together, not from
what was last entered.
```

After:

```
Fixed a dot on selected notes also dotting the next note entered

Adding a dot to selected notes, with the palette's dot or double-dot
button or the dot key, also changed the value for new notes. The dot
button stayed lit and the next note entered came out dotted. Now only
the selected notes change.

With nothing selected, the dot still applies to the next note entered.

A tied note's dots are now added to the combined value of its tied
pieces, not to the last value entered.
```

Another, with a measurement:

```
Changed debug builds to keep only line tables

Debug builds and tests now set [profile.dev] debug = "line-tables-only".
Backtraces still show file and line, but a debugger can't show
variables. To debug, build with CARGO_PROFILE_DEV_DEBUG=true. Release
builds are unchanged.

From a clean target, score_ffi's tests took target/ from 7.8 GB to
6.9 GB and the build from 39 s to 37 s.
```

A longer one, before:

```
Messages: toasts at the top of the score for what needs no answer

What only had an OK is a toast at the top of the score's room, centred past
the gutter, under the toolbar: gone 3 seconds after it's first drawn, or when
it's clicked (anywhere on it; nothing under it gets the click). The newest 3
show, one under another, over everything; the same one said again is shown
again, newest. They take no keys: Enter and Esc stay the score's or the open
panel's. The timed notices, the message where the score would be (no score, an
error, the font missing) and that a newer version was installed are toasts.
A long message (its own line breaks, or over 120 characters) is still a card
in the middle with its OK; a notice is a toast however long, so a hint while
typing (the lyrics') never takes Esc. Questions are cards as before.

paint.rs: a rounded box drawn at the window's pixels is put on the pixel grid,
its pieces no longer meeting at a fraction of a pixel (a lighter seam inside
a card's right edge).
```

After:

```
Added toasts for messages that need no answer

Messages that only had an OK button now appear as toasts at the top of
the score area, under the toolbar and centred past the gutter. A toast
goes away 3 seconds after it first appears, or when it's clicked. A
click anywhere on it closes it and doesn't reach what's underneath.

Up to 3 toasts show at once, stacked, above everything else. A message
repeated is shown again as the newest. Toasts take no keys, so Enter
and Esc still go to the score or the open panel.

These are toasts now: the timed notices, the message shown in place of
the score (no score, an error, the missing font), and the notice that
a newer version was installed. A long message, with its own line
breaks or over 120 characters, is still a card in the middle with an
OK button. Notices are toasts however long they are, so a hint while
typing lyrics never takes Esc. Questions are still cards.

paint.rs now snaps a rounded box drawn at window pixels to the pixel
grid. Its pieces used to meet at a fraction of a pixel, which left a
lighter seam inside a card's right edge.
```
