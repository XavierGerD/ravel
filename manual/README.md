# Ravel's manual

The manual is built by [mdBook](https://rust-lang.github.io/mdBook/) from `src/`, and published under the site, at
<https://xaviergerd.github.io/ravel/manual/>, by `.github/workflows/pages.yml`. A pull request builds it too, and
fails if it doesn't build or a link inside it goes nowhere.

It's also built into the editor (`core/score_ffi/build.rs`), and *Manual* on the View tab opens that copy: written out
to `ScoreEditor/Manual` in REAPER's resource folder, with the keys named as the system names them and the shortcut
REAPER has for the editor. A build with no `mdbook` on its PATH has none built in, and opens the one online.

## An entry

An entry is one file in `src/<part>/`, for one thing Ravel does. Its line in `src/SUMMARY.md` puts it in the
sidebar, the search and the print page; nothing else lists it.

An entry not written yet is a line with no file, `- [Ties]()`, greyed out in the sidebar. To write it:

1. Copy `TEMPLATE.md` to `src/<part>/<entry>.md`, such as `src/note-entry/ties.md`, and fill it in.
2. Give its line the file: `- [Ties](note-entry/ties.md)`.

A new entry is a new line where it belongs. An entry's own sections can go in the sidebar under it, indented:

```markdown
- [MIDI profile per instrument](midi/profiles.md)
  - [A profile's settings](midi/profile-settings.md)
```

Links between entries are relative to the file they're in: `[Link mode](../midi/link-mode.md)`.

## Write it once

What's already written somewhere in the repository is included, not copied: `src/midi/profile-settings.md` is
`core/score_core/profiles/SETTINGS.md` itself, by

```markdown
{{#include ../../../core/score_core/profiles/SETTINGS.md}}
```

## Keys

A key an entry names is the shortcut's in `core/score_core/src/shortcuts.rs`, by its id, with its keys as the table has
them:

```markdown
Copy with <kbd data-key="copy">Ctrl+C</kbd>.
```

`js/keys.js` names them as the system does (Command for Ctrl and Option for Alt, on macOS), from `js/shortcuts.js`, which
the editor writes again next to the copy it opens. `<kbd data-key="toggle">None set</kbd>` is REAPER's shortcut for the
editor. The table's tests fail on a key an entry names that isn't the table's.

`src/files/keyboard-shortcuts.md` and `js/shortcuts.js` are written from the table: change the table, then

```sh
RAVEL_WRITE_MANUAL=1 cargo test -p score_core shortcuts
```

## See it

```sh
cargo install mdbook --locked
mdbook serve manual --open
```

`mdbook serve` rebuilds the pages as you save. `mdbook build manual` writes them to `manual/book/`, which git ignores.
