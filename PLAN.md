# Ravel: plan for now

**Goal for this stretch:** score edits in MuseScore (notes, slurs, articulations, dynamics,
techniques) reach a DAW as MIDI, through per-instrument profiles (keyswitches, CCs, program
changes, velocity). The first DAW is REAPER, plus Standard MIDI Files, which work in any DAW.
Everything above the DAW adapter stays DAW-agnostic, and nothing reaches into MuseScore's
internals.

The REAPER Score Editor (`ReaperTools/ReaperScoreEditor`, its `MIDI_PROFILES.md`) is a reference
for the idea only: profiles, the Link mode, generated vs adjusted vs playback-only MIDI. No code is
carried over.

## Decided

| | |
|---|---|
| Core language | Rust, with a C interface for the adapters |
| MuseScore | 4.5 or later (the first release with the WebSocket API in release builds) |
| First DAW | REAPER, plus Standard MIDI Files |
| Repeats | written order in v0; the repeat structure is recorded in the format from the start, and unrolling comes later as its own step in the engine |
| Direction | MuseScore → DAW only (the Push mode); hand edits in the DAW are kept, never read back |
| Testing | No Python. Rust throughout: `cargo test` for the engine; saved outputs compared as snapshot tests (the `insta` crate); the JSON Schemas checked from Rust (the `jsonschema` crate); the headless MuseScore runs driven by a Rust test runner (`cargo xtask`), not by scripts. CI only calls `cargo` |

## Layers

| Layer | Knows about | What it is |
|---|---|---|
| 1. Source adapter | MuseScore | `ravel-musescore`: a MuseScore extension (the 4.4+ manifest format) that reads the open score and sends it out as a neutral score |
| 2. Neutral score format | neither | `ravel-score`: a versioned JSON format and its Rust types |
| 3. Rules engine | neither | `ravel-engine`: profile + neutral score → performance events, each tagged with the marking that made it; diff of two renders |
| 4. Sync core | an abstract clip | in `ravel-engine`: generated vs adjusted vs hand-drawn events, and the patch to write, against a `Clip` interface |
| 5. DAW adapters | one DAW each | `ravel-smf` (a command-line tool), `ravel-reaper` (a REAPER extension) |

(`ravel` and `ravel-core` are taken on crates.io by unrelated projects; the names above were free
on 2026-11-09. It matters only if the crates are published.)

Only two files of the extension may depend on MuseScore: its mapping from MuseScore's terms to
the vocabulary, and its table of what each MuseScore version supports.

## Phase 0: try the risky parts first (a few days)

Each check gets a yes or no answer, and the plan changes if one fails.

1. **Extension basics on MuseScore 4.7.x (a release build):**
   - A manifest-based extension reads `curScore` and connects to a localhost WebSocket echo
     server through `api.websocket`.
   - Measure how long one full walk of a large score takes (30 staves × 200 bars).
2. **A timer inside an extension:**
   - Does a QML `Timer` (or something like it) run while MuseScore is open?
   - Can a change be spotted cheaply? Options: a hash over measures, or a quick count of elements.
   - *If not:* updates are sent with a "Send to DAW" command only.
3. **Headless run:** `mscore -j job.json --extension <uri>` runs the extension against a fixture
   score on macOS and Linux. This is what CI will use.
4. **Part identity:** does the API expose a stable id for a part?
   - *If not:* generate a UUID per part and keep it in the score with `setMetaTag`.
5. **Upstream, started early because it takes a while:** open a MuseScore issue (and maybe a PR)
   to bring back `onScoreStateChanged` for extensions. It's a small change that unlocks live
   updates without a fork. (Contributions need MuseScore's CLA.)

**Done when:** each check has a written answer, and the transport (WebSocket, or a file plus a
command) is decided.

## Phase 1: neutral score format v0

- **A JSON Schema with a version number, covering:**
  - **Parts:** stable id, name, MusicXML sound id (`wind.flutes.flute`), staves and voices.
  - **Notes:** written start and length in quarter notes, as exact fractions (`[num, den]`) so
    nothing gets rounded. Plus pitch, tuning offset and voice. Tied notes are merged, and grace
    notes are flagged.
  - **Markings:** a fixed vocabulary, each with its scope (note, span or point), start, end and
    voice:
    - dynamic levels ppp–fff, plus fp, sfz and hairpins
    - staccato, staccatissimo, tenuto, accent and marcato
    - techniques (pizz., arco, col legno, sul tasto, sul pont., harmonics, snap pizz.,
      flutter-tongue)
    - mutes
    - vibrato
    - slur, portamento, let ring and pedal
    - tremolo strokes
  - **Timing:** the tempo map and time signatures.
  - **Repeats:** repeat barlines, voltas, D.C. and D.S., coda and fine, recorded but not unrolled.
- **Fixtures:** 10–15 small `.mscz` scores that together use every marking, each with its expected
  JSON written by hand.

**Done when:** the schema validates the expected JSON for every fixture (a `cargo test` in
`ravel-score`).

## Phase 2: the MuseScore extension (`ravel-musescore`)

- **Reading the score:** it walks the score and writes neutral JSON.
- **MuseScore names in one file:** all of the mapping from MuseScore's terms to the vocabulary
  (articulation symbols, `dynamicType`, `playTechType`, spanner types) lives in one mapping file.
- **One versions file:** everything that depends on the MuseScore version lives in one table keyed
  on `mscoreMajorVersion` and `mscoreMinorVersion`.
- **Sending:** a "Send to DAW" command, plus the timer from Phase 0 if it works. It sends over
  WebSocket, and writes a file when there's no connection.
- **CI:** a matrix over MuseScore 4.5, 4.6 and 4.7, plus 5.0 nightlies (allowed to fail, as an
  early warning). Each runs `cargo xtask musescore-check`: it runs the extension headless on the
  fixtures (`mscore -j ... --extension ...`) and compares the JSON with the expected output.

**Done when:** every fixture passes on every release in the matrix.

## Phase 3: the engine (`ravel-engine`, Rust, with a C interface)

- **Profile format v1:** a JSON Schema with these rule types:
  - `none`
  - `keyswitch`: note, velocity, channel; latching, with an `ord` rule for when a marking ends
  - `cc`: controller and value, or a ramp for hairpins
  - `program`
  - `shorten`
  - for dynamics: from a CC, from velocity, or both
- **Choosing a profile for a part:**
  - The score's metadata names one, if it does.
  - Otherwise, the default for the part's sound id.
  - Otherwise, none.
- **Render:** score plus profile → events in quarter notes (notes, CCs, program changes, keyswitch
  notes), each tagged with the marking that made it.
- **Diff:** comparing two renders gives the spans that changed.
- **Sync (Push only):** against a `Clip` interface (read events in a span, apply a patch, keep a
  data blob with the clip). It tells generated, adjusted and hand-drawn events apart, and works
  out a patch that never touches hand-drawn events.
- **Tests:** unit tests, plus saved renders of every fixture through two or three sample profiles.

**Done when:** the fixtures render to the expected events, and patching an adjusted clip keeps the
hand-made events.

## Phase 4: the first two outputs

1. **`ravel-smf` first.** A command-line tool: neutral JSON plus profiles in, one `.mid` per part
   out. It proves the engine works end to end with no DAW, and it works in any DAW from day one.
2. **`ravel-reaper`:**
   - A REAPER extension that runs the WebSocket server.
   - One track per part, tagged with the part's id; the tempo map and time signatures written.
   - `Clip` implemented with REAPER's MIDI functions and per-take data.
   - Each update applied as one undo step, touching only the changed spans.

**Done when:** in REAPER, editing a slur or a dynamic in MuseScore and sending it changes only that
span. A CC1 swell drawn by hand in REAPER survives the update.

## Ongoing

- **New MuseScore releases:** a scheduled CI job watches MuseScore's releases and runs the matrix
  on each new one.
- **One surface only:** nothing outside the extension's mapping and versions files may depend on
  MuseScore.

## Not in this stretch

- the player plugin (CLAP/VST3/AU) for DAWs without a usable scripting API
- a separate hub process
- Live and Bitwig adapters
- the MusicXML fallback reader (a version-proof source, which also brings in Dorico, Sibelius and
  Finale)
- a profile editor UI (profiles are hand-edited JSON, checked by the schema, for now)
- DAW → MuseScore sync
- tremolo as repeated notes, ornaments, rit./accel.
- unrolling repeats
- the one-file save, for moving a project between DAWs (see *Later: the one-file save*)

The format and interfaces are designed so these can be added later without breaking changes.

## Later: the one-file save

**Goal:** a project moves from one DAW to another (REAPER to Cubase, say) as **one file** that
keeps everything: the score with its layout (slur shapes, note spacing, page and system breaks,
staff spacing) and the performance (each part's MIDI events, hand edits included).

**The file:** a compressed MusicXML file (`.mxl`). It's a zip, and the MusicXML spec allows other
files in it next to the score.

```
Concerto.mxl                  one file (a zip)
├── META-INF/container.xml    required by MusicXML: says where the score is
├── score.musicxml            notes, markings, layout
└── ravel.json                Ravel's data: parts, profiles, the performance (MIDI events), sync state
```

- **`score.musicxml`** is written with its layout: note positions (`default-x`), slur curves
  (`bezier-x` / `bezier-y`), breaks (`<print new-page/new-system>`), page, system and staff
  spacing.
- **`ravel.json`** holds what only Ravel uses: a format version, each part's id and profile, the
  performance as plain events (notes, CCs, program changes, keyswitches, with times), and the sync
  state (what Ravel generated and last rendered, so hand edits stay apart in the new DAW).
- **Optional:** the `.mscz` itself, for a pixel-exact return to MuseScore.

**Why this shape:**
- Any notation app opens it as a score (MuseScore, Cubase, Dorico, Sibelius, Finale) and ignores
  `ravel.json`. A DAW without a Ravel adapter still gets the score and its layout.
- Ravel reads all of it, so the performance and the hand edits come back in full.
- Rejected: plain MusicXML with Ravel's data in a `<miscellaneous-field>` (CC curves, keyswitches
  and sync state squeezed into a text field, dropped by other apps when they re-save), and a MIDI
  file with layout in meta events (DAWs drop them on save, and MIDI has no slurs, systems or pages).

**What survives a move between apps:**
- Kept well: page and system breaks, staff spacing, stem and slur direction, above/below
  placement, beam groups, hidden elements, text positions as offsets.
- Kept roughly: slur shapes and note spacing. Each notation program lays music out its own way, so
  Cubase reads the positions and still looks like Cubase.
- Exact only in the program that wrote it (hence the optional `.mscz`).

**Where it fits:**
- One more agnostic piece (`ravel-bundle`: writes and reads the file); the DAW adapters feed it.
  No layer changes.
- It needs the MusicXML reader (above) to bring a score in from the file.
- REAPER has no MusicXML import, so opening the file in REAPER goes through `ravel-reaper`.
- Until a Cubase adapter exists, Cubase gets the score from the file through its MusicXML import,
  and the performance through a MIDI file `ravel-smf` writes from `ravel.json`, without Ravel's
  sync state.

## Still open

- Repository location and license. The extension talks to MuseScore over a socket and isn't
  derived from its GPL code, so the engine can use any license.

## What we know about MuseScore

Read from the source on 2026-11-09 (master, `8b35869b29`, version 5.0.0 in development).

- **Plugin and extension API:** `src/engraving/api/v1`. Extensions get the same score access as
  plugins (`api.engraving`), plus `api.websocket` and `api.websocketserver`
  (`muse/framework/extensions/api/v1/extapiv1.h`).
- **WebSocket:** added in September 2024, first in v4.5. Off by default
  (`MUSE_MODULE_NETWORK_WEBSOCKET`), on in the release CI builds (`MUSESCORE_BUILD_WEBSOCKET=ON` in
  `buildscripts/ci/*`). A local build needs it switched on.
- **No edit notifications:** `PluginAPI::endCmd`, which emits `scoreStateChanged`, is never called.
  `onScoreStateChanged` doesn't fire in MuseScore 4 or 5.
- **Readable markings:** articulation `symbol`, `dynamicType`, `velocity`, `hairpinType`,
  `playTechType` (Natural, Pizzicato, Open, Mute, ColLegno, SulPonticello, SulTasto, Vibrato,
  Harmonics...), `tremoloType`, spanners with `spannerTick` / `spannerTicks`. Only one kind of
  mute: straight, cup, harmon and the rest need reading from text, as do senza vib. and molto vib.
- **Headless:** `mscore -o <file>` exports by extension; `mscore -j job.json --extension <uri>`
  runs an extension in a conversion job (added August 2024).
- **File output from scripts:** `FileIO.write`, and `writeScore(score, path, "musicxml")`.
- **MusicXML export with layout** (`src/importexport/musicxml`): with *export layout* on
  (`exportLayout`, and `exportBreaksType` for breaks), it writes note positions (`default-x`),
  slur curves (`bezier-x` / `bezier-y`) and `<print new-page/new-system>`.
- **MuseScore's own VST playback** (`muse/framework/vst/internal/synth/vstsequencer.cpp`): velocity
  from dynamics, CC64 for pedal, CC66 for l.v., pitch bend. No keyswitches or articulation CCs.
  MIDI out carries no playback.
- **Internals, not to be used:** `PlaybackModel` / `INotationPlayback::trackPlaybackData` hold the
  richest data (about 120 articulation types, dynamics curves, repeats unrolled), but they're
  internal C++ that changes often; using them would mean a fork.
