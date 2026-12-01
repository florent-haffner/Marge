# Development

## Requirements

- Stable Rust (edition 2024, Rust ≥ 1.88): `brew install rustup && rustup default stable`, or
  [rustup.rs](https://rustup.rs). The Makefile finds `cargo` even when rustup (installed by Homebrew) is not on
  the shell's PATH.
- Linux: the GTK 3 headers (`sudo apt install libgtk-3-dev`).
- Optional: `ffmpeg` (for `ffprobe`), used by the video suggestions.

## Commands

```bash
make check          # cargo fmt --check, clippy -D warnings, tests: before every commit
make test
make fmt
make run DIR=…      # build, replace the installed Relief (one Dock / launcher icon), start it here
make install        # optimized build in place of the installed Relief
make dev-certificate # macOS, once: local certificate, so that permissions survive rebuilds
make app-macos      # dist/Relief.app
make clean          # removes target/ and dist/
```

`make help` lists every target.

## Tests

`make test` runs:

- the **core tests**: scanning, statistics, suggestions, safeguards, errors, version comparison…;
- the **view logic**: filters, sorting, breadcrumb, selection…;
- **end-to-end scenarios** that drive the real application without a screen using
  [`egui_kittest`](https://crates.io/crates/egui_kittest), finding elements by their accessibility label:
  scanning a folder, navigation, shortcuts, search, a cancelled trash dialog, an unreadable folder, a new version
  announcement.

They run in a few seconds, without a screen or graphics acceleration. Tests that need the network are ignored by
default: `cargo test -- --ignored`. Two ignored tests touch the machine and are run by hand: `real_sessions`
(counts the tabs read from the browsers' sessions) and `real_browsers` (lists the tabs of open browsers; with
`RELIEF_TABS_CLOSE=1`, saves them and then closes them).

`Relief --crash-test` crashes on purpose, to check the crash report: it shows up at the next launch.

## Repository rules

- Commit messages in French, imperative mood, no prefix, with a body explaining the why as `- ` lists.
- Every deletion goes through `src/safety.rs`.
- Ideas not handled right away go to `TODO.md`.
