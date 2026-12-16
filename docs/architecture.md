# Architecture

The repository holds two targets:

- the **`marge`** library (`src/lib.rs`): the whole core, with no interface and no graphics dependency;
- the **`Marge`** executable (`src/main.rs`, `src/ui/`): the egui interface, which calls the library.

This split lets the core be tested on its own and other front ends be added without touching the interface: the
MCP server (`Marge --mcp`, `src/mcp/`) is one, in the same executable.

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
| `models/`        | local AI models: `ollama` (manifests, shared blobs counted once), `docker` (`models.json`), `huggingface` (hub cache, per repository), `lmstudio`, `loose` (GGUF and safetensors files of 500 MB or more in the home folder); probable duplicates by base name; removal by the tool's command or to the trash |
| `mcp/`           | MCP server on stdio (`Marge --mcp`): JSON-RPC protocol (`mod.rs`) and read-only tools (`tools.rs`) that call `analysis`, `cleaning`, `models` and `system` |
| `video/`         | `probe` (what `ffprobe` reads), `encoding` (`ffmpeg` settings, hardware encoder), and the batch optimisation: `queue`, `batch` (encode, verify, put in place), `quarantine` (originals set aside, then purged) |
| `safety/`        | protected paths, checked before any deletion: `paths`, `caches`, `browsers`, `apps`, `models` (the model folders that may go) and `own` (Marge's own files) |
| `system/`        | `fs` (space actually used, reveal, open, the only move-to-trash function, path canonicalisation, test folders), `places` (quick locations, volumes, network mounts), `volume` (capacity: total, used, free), the clock (`now`) |
| `release/`       | `update` (looking for a newer release on GitHub, announced once `selfupdate` finds this system's file published), `selfupdate` (download, checksum, install in place, relaunch) |
| `crash.rs`       | crash reports: `panic` hook, masking, prefilled GitHub issue                      |
| `prefs.rs`       | preferences kept between launches (`settings.json`)                               |
| `notices.rs`     | licence notices of the dependencies, embedded in the executable                  |
| `format.rs`      | formatting of sizes, numbers, ages and dates, as the interface shows them         |
| `error.rs`       | shared error type (`marge::Error`), messages in French                           |

## MCP server

How an assistant's request reaches the core:

```mermaid
flowchart LR
    client[AI assistant<br/>Claude Code] -->|JSON-RPC line on stdin| server[mcp::serve<br/>initialize, tools/list, tools/call]
    server --> tools[mcp::tools<br/>read-only]
    tools -->|scan, stats, suggest| analysis[analysis]
    tools -->|discover, proposed| cleaning[cleaning::cleanup]
    tools -->|discover| models[models]
    tools -->|space| volume[system::volume]
    tools -->|JSON text on stdout| client
```

- The protocol part needed (initialize, ping, tools/list, tools/call, notifications) is written on `serde_json`
  rather than taken from an MCP crate: the official Rust SDK (`rmcp`) brings an async runtime (tokio) and macros
  into an executable that has none, for four methods. Protocol versions 2024-11-05 to 2025-06-18 are accepted.
- The tools return JSON as text, sizes both in bytes and as people read them. None deletes: the core functions that
  delete are not reachable from `mcp/`.
- Folder scans use the « Réglages » options (`prefs.rs`); suggestions skip `ffprobe` to answer faster.

## Local AI models in the interface

The models are a card of « Vue d'ensemble », under the browsers, rather than a category of « Suggestions »:
suggestions depend on the folder scanned in Analysis, while the models live in fixed places (hidden tool folders
a scan skips by default) and are found without choosing a folder, like the caches and browsers of the overview.
Their removal also differs from a suggestion's (a tool command rather than the trash), and has its own
confirmation (`ui/views/models.rs`).

## Interface

| Module                                    | Role                                                            |
|-------------------------------------------|-----------------------------------------------------------------|
| `ui/app/`                                 | application state (`mod.rs`), sections and views (`view.rs`), one frame of the window (`frame.rs`), background jobs (`jobs/`, one file per subject), video batches (`videos/`), sidebar, top bar, screens, dialogs, shortcuts |
| `ui/views/`                               | one view per file: system overview, browsers, local AI models, Analysis tabs (summary, explorer, files, suggestions), cleanup details, applications, settings |
| `ui/widgets/`                             | widgets by family: layout, buttons, charts, treemap, dialogs    |
| `ui/file_filter.rs`, `ui/plans.rs`        | state shared by the app and the views: the file table filter, and what waits for the user's go (smart cleanup, browser data, models) |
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
