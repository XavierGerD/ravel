# Ravel's manual

The manual is built by [mdBook](https://rust-lang.github.io/mdBook/) from `src/`, and published under the site, at
<https://xaviergerd.github.io/ravel/manual/>, by `.github/workflows/pages.yml`. A pull request builds it too, and
fails if it doesn't build or a link inside it goes nowhere.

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

## See it

```sh
cargo install mdbook --locked
mdbook serve manual --open
```

`mdbook serve` rebuilds the pages as you save. `mdbook build manual` writes them to `manual/book/`, which git ignores.
