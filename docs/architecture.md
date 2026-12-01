# Architecture

The repository holds two targets:

- the **`relief`** library (`src/lib.rs`): the whole core, with no interface and no graphics dependency;
- the **`Relief`** executable (`src/main.rs`, `src/ui/`): the egui interface, which calls the library.

This split lets the core be tested on its own and other front ends be added (JSON command line, MCP server: see
the TODO) without touching the interface.

## Data flow

```text
folder ──scan (rayon, parallel)──▶ Tree (node arena)
                                    ├─▶ stats    : breakdowns, ages, sizes of the displayed subtree
                                    └─▶ suggest  : videos, duplicates, heuristics ──▶ safety filter
cleanup / apps ──▶ targets to empty or uninstall ──▶ fs::trash_all ──▶ safety::protected
```

- `scan` walks the folder in parallel and builds a flat `Tree`: a `Vec<Node>` where each node points to its
  parent and children by index (`NodeId`). It is compact and fast to traverse.
- Statistics are recomputed whenever the displayed folder changes; suggestions are computed once per scan, in
  the background, and can be cancelled.

## Core modules

| Module            | Role                                                                              |
|-------------------|-----------------------------------------------------------------------------------|
| `scan.rs`         | parallel walk, progress, cancellation                                             |
| `model.rs`        | node arena (`Tree`, `Node`), file categories                                      |
| `stats.rs`        | statistics of a subtree (breakdowns, weighted median age…)                        |
| `suggest/`        | suggestions: shared filter, video (`ffprobe`), duplicates, heuristics             |
| `cleanup.rs`      | trash and known caches (browsers, developer tools)                                |
| `temp.rs`         | old temporary files that can go, extensions always kept                           |
| `firefox.rs`      | Firefox history, cleared inside its database after a copy                         |
| `autoclean.rs`    | weekly cleanup: `--auto-clean`, launchd agent, systemd timer, scheduled task      |
| `apps/`           | installed applications: one module per platform, uninstallation                  |
| `safety.rs`       | protected paths, checked before any deletion                                      |
| `fs.rs`           | space actually used (sparse files, hard links), reveal, open, the only move-to-trash function |
| `places.rs`       | quick locations, volumes and network mounts                                       |
| `volume.rs`       | volume capacity: total, used, free                                                |
| `tabs/`           | browser tabs: list (AppleScript, SNSS and `jsonlz4` session files), save as bookmarks, close |
| `crash.rs`        | crash reports: `panic` hook, masking, prefilled GitHub issue                      |
| `transcode.rs`    | batch video optimisation: queue, encoding, verification, originals set aside      |
| `update.rs`       | looking for a newer release on GitHub                                             |
| `privacy.rs`      | browser history, cookies and site data, restored tabs: found per profile, cleared on demand |
| `prefs.rs`        | preferences kept between launches (`settings.json`)                               |
| `util.rs`         | formatting of sizes, numbers, ages and dates; path canonicalisation               |
| `error.rs`        | shared error type (`relief::Error`), messages in French                           |

## Interface

| Module                                    | Role                                                            |
|-------------------------------------------|-----------------------------------------------------------------|
| `ui/app/`                                 | application state and window: background jobs, sidebar, top bar, screens, dialogs, shortcuts |
| `ui/views/`                               | one view per file: system overview, browsers, Analysis tabs (summary, explorer, files, suggestions), cleanup details, applications, settings |
| `ui/widgets/`                             | widgets by family: layout, buttons, charts, treemap, dialogs    |
| `i18n.rs` (library) and `locales/*.json`  | translation: the French text in the code is the key; `tr` / `trf` look it up in the English, Italian and German catalogs (falling back to French), the language follows the system or the settings; a test checks that every text has its three translations with the same placeholders |
| `ui/fonts.rs`, `icons.rs`, `theme.rs`, `png.rs` | system font, icons (including the drawn application icon), light and dark palettes, PNG writing |

Principles:

- **Background jobs.** Scanning, suggestions, cleanup, applications and updates run on named threads
  (`ui/app/jobs.rs`). They send their result through a channel (`Msg`) that wakes the interface up; the
  interface thread never blocks.
- **Views without side effects.** Views are split into short functions that return what the user asked for (a
  navigation, an action) instead of changing state in the middle of drawing. That logic is tested without a
  screen.
- **Accessibility.** Hand-drawn widgets declare their role and label (`widget_info`): screen readers read them,
  and end-to-end tests find them the same way.

## Code rules

Checked by `make check` (see `[lints]` in `Cargo.toml`):

- no `unsafe` code (`forbid`): system calls go through crates that wrap it;
- no `unwrap` outside tests, no `dbg!` nor `todo!`;
- Rust 2018 idioms, no clippy warning, `rustfmt` formatting;
- code, comments and documentation in English; the interface is in French.
