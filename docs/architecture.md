# Architecture

The repository holds two targets:

- the **`marge`** library (`src/lib.rs`): the whole core, with no interface and no graphics dependency;
- the **`Marge`** executable (`src/main.rs`, `src/ui/`): the egui interface, which calls the library.

This split lets the core be tested on its own and other front ends be added (JSON command line, MCP server: see
the TODO) without touching the interface.

## Data flow

How a scanned folder becomes figures and suggestions, and how every deletion is filtered:

```mermaid
flowchart LR
    folder[(chosen folder)] -->|parallel walk, rayon| scan[analysis::scan]
    scan -->|Tree: node arena| stats[analysis::stats<br/>breakdowns, ages, sizes]
    scan -->|Tree| suggest[analysis::suggest<br/>videos, duplicates, heuristics]
    suggest -->|items| filter[shared filter<br/>protected paths dropped]
    cleanup[cleaning::cleanup<br/>apps] -->|targets to empty or uninstall| trash[system::fs::trash_all]
    trash -->|each path| safety[safety::protected]
```

- `scan` walks the folder in parallel and builds a flat `Tree`: a `Vec<Node>` where each node points to its
  parent and children by index (`NodeId`). It is compact and fast to traverse.
- Statistics are recomputed whenever the displayed folder changes; suggestions are computed once per scan, in
  the background, and can be cancelled.

## Core modules

The library is grouped by role, one folder each:

| Folder or module | Role                                                                              |
|------------------|-----------------------------------------------------------------------------------|
| `analysis/`      | `scan` (parallel walk, progress, cancellation), `model` (node arena `Tree`, `Node`, file categories), `stats` (breakdowns, weighted median age…), `suggest/` (shared filter, videos, duplicates, heuristics) |
| `cleaning/`      | `cleanup` (trash and known caches: browsers, developer tools), `temp` (old temporary files that can go, extensions always kept), `autoclean/` (weekly cleanup: `--auto-clean`; launchd agent, systemd timer or scheduled task, one file per system) |
| `browsers/`      | `privacy` (history, cookies and site data, restored tabs: found per profile, cleared on demand), `firefox` (history cleared inside its database after a copy), `tabs/` (list through AppleScript or the session files, `session/firefox` and `session/chromium`; save as bookmarks; close) |
| `apps/`          | installed applications: one module per platform, uninstallation                  |
| `video/`         | `probe` (what `ffprobe` reads), `encoding` (`ffmpeg` settings, hardware encoder), and the batch optimisation: `queue`, `batch` (encode, verify, put in place), `quarantine` (originals set aside, then purged) |
| `safety/`        | protected paths, checked before any deletion: `paths`, `caches`, `browsers`, `apps`, and `own` (Marge's own files) |
| `system/`        | `fs` (space actually used, reveal, open, the only move-to-trash function), `places` (quick locations, volumes, network mounts), `volume` (capacity: total, used, free) |
| `release/`       | `update` (looking for a newer release on GitHub), `selfupdate` (download, checksum, install in place, relaunch) |
| `crash.rs`       | crash reports: `panic` hook, masking, prefilled GitHub issue                      |
| `prefs.rs`       | preferences kept between launches (`settings.json`)                               |
| `notices.rs`     | licence notices of the dependencies, embedded in the executable                  |
| `util.rs`        | formatting of sizes, numbers, ages and dates; path canonicalisation               |
| `error.rs`       | shared error type (`marge::Error`), messages in French                           |

## Interface

| Module                                    | Role                                                            |
|-------------------------------------------|-----------------------------------------------------------------|
| `ui/app/`                                 | application state (`mod.rs`), sections and views (`view.rs`), one frame of the window (`frame.rs`), background jobs (`jobs/`, one file per subject), video batches (`videos/`), sidebar, top bar, screens, dialogs, shortcuts |
| `ui/views/`                               | one view per file: system overview, browsers, Analysis tabs (summary, explorer, files, suggestions), cleanup details, applications, settings |
| `ui/widgets/`                             | widgets by family: layout, buttons, charts, treemap, dialogs    |
| `i18n.rs` (library) and `locales/*.json`  | translation: the French text in the code is the key; `tr` / `trf` look it up in the English, Italian and German catalogs (falling back to French), the language follows the system or the settings; a test checks that every text has its three translations with the same placeholders |
| `ui/fonts.rs`, `icons.rs`, `theme.rs`, `png.rs` | system font, icons (including the drawn application icon), light and dark palettes, PNG writing |

Principles:

- **Background jobs.** Scanning, suggestions, cleanup, applications and updates run on named threads
  (`ui/app/jobs/`). They send their result through a channel (`Msg`) that wakes the interface up; the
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
