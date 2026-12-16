# TODO

Interface labels are quoted in French, the source language of the translations, with their English meaning.

## Requested

What the author of the project asked for, with the date.

- [x] **Refactor** (2026-12-15): split the long files by responsibility, into coherent folders. Done on 15 December
      2026: the core is grouped by role (`analysis/`, `cleaning/`, `browsers/`, `system/`, `release/`, `video/`,
      `safety/`), the long interface files are split (`ui/app/jobs/`, `ui/app/videos/`, `view.rs`, `frame.rs`), see
      [Architecture](docs/architecture.md).
- [x] **MCP server** (2026-12-16): let Claude interact with Marge through MCP (look at the disk, read the suggestions,
      prepare a cleanup), then bump the version and publish the release on GitHub. Done on 16 December 2026:
      `Marge --mcp`, five read-only tools (overview, folder analysis, suggestions, cleanup preview, local models),
      version 0.2.0; see the README's « Using Marge from Claude Code ».
- [x] **Local AI models** (2026-12-16): show the Hugging Face caches and the models installed on the machine (Ollama,
      Docker Model Runner, LM Studio, Hugging Face, llama.cpp…) with their size, so that space is easy to free when
      needed. Done on 16 December 2026: a card of « Vue d'ensemble » (Ollama, Docker Model Runner, Hugging Face,
      LM Studio, loose GGUF and safetensors files), with probable duplicates and removal after confirmation.

## Suggested

Ideas noted while working, plus everything written before 2026-12-15, when the origin was not recorded.

### Top priority

- [ ] **MCP: a confirmed cleanup tool** (16 December 2026): the MCP server only reads in 0.2.0. A next step could
      let the assistant *prepare* a cleanup (trash, caches, a model) that Marge's window then shows for the user to
      confirm, so that nothing is ever deleted without a click in Marge.
- [ ] **Local models: more tools** (16 December 2026): Jan, GPT4All, `llama.cpp`'s own cache (`~/Library/Caches/llama.cpp`,
      `~/.cache/llama.cpp`), ComfyUI and Stable Diffusion checkpoints, and LM Studio's relocated download folder
      (its `settings.json`), which Marge does not read yet.

- [x] **Refactoring: duplicates and unused code** (15 December 2026; the author lifted the approval step that day):
      every public item of the library, every Cargo dependency, script and translation key was looked up, usages
      in tests, the Makefile, the CI and the docs included. Removed: two functions used only by tests
      (`privacy::supported`, `i18n::tr_in`, now inside their tests) and two untranslated catalogue entries
      (`flatpak uninstall`, `snap remove`). clippy finds nothing unused in the interface.
  - Duplicates looked at and kept apart, because they differ: the HTTP agents of `update.rs` and `selfupdate.rs`
    (10 s and 15 min timeouts), `lsregister` (Rust and shell), the install scripts (macOS and Linux), the lists of
    cache names (hidden folders kept by the scan, suggestion labels, cleanup paths).
  - `make check` green, and every view drawn the same before and after (shapes compared in both languages and
    themes, dialogs included).

### Distribution

- [x] Rename Strata to **Relief** (26 November 2026): "Strata" was already taken (`strata` crate, lgse/strata file
      manager, STRATA trademarks for software). Code, binary, identifier `io.github.…relief`, update URL and docs
      renamed; the old `…strata.auto-clean` scheduled task is removed and replaced at launch. Folders created under
      the old name (`~/Documents/Strata`, logs, « Originaux remplacés (Strata) ») are not carried over.
- [x] Rename Relief to **Marge** (3 December 2026), with a new icon (isometric strata): "Relief" did not say what
      the app is for; « Marge » is the free-space reserve a disk needs. Descriptor: « Marge — Analyse et nettoyage
      du disque » / "Disk Space & Cleanup". Code, binary, identifier `io.github.…marge`, packages and docs
      renamed; the `…relief.auto-clean` scheduled task is removed and replaced at launch, and `settings.json` is
      moved from the Relief folder. Relief 0.2.x cannot update itself to Marge (it looks for `Relief-*` assets):
      install Marge once by hand. The GitHub repository is renamed the same evening.
- [ ] Trademarks and domains for Marge: check INPI and EUIPO. The only `marge` crate is a 2019 GitLab CLI
      (checked on 3 December 2026). For Relief: US trademark RELIEF 90252354 abandoned, `relief.app` and
      `getrelief.app` taken, `relief.dev` and `reliefdisk.app` free (26 November 2026).
- [x] macOS release: universal `.dmg` (Apple Silicon + Intel), built on the Mac from the tag's sources and uploaded
      with `make release-macos UPLOAD=1` (`scripts/release_macos.sh`); macOS runner minutes are no longer used.
- [x] Linux release (AppImage and `.tar.gz`, x86_64 and ARM64) and Windows release (installer and `.zip`) in the same
      release as macOS (`.github/workflows/release.yml`).
- [x] Developer ID signing and macOS notarization ready in the Makefile, active as soon as the secrets exist (see
      `docs/distribution.md`).
- [ ] Apple Developer account ($99/year) and `MACOS_*` / `NOTARY_*` secrets in the repository.
- [ ] Windows signing: SignPath Foundation (free for open source, on application) or Azure Trusted Signing
      (~$10/month); until then, SmartScreen warns on first launch.
- [x] One-line Linux installation (`scripts/install-linux.sh`, copied from the README): latest version, checksum
      verified, `~/.local/bin` and a menu entry; tested in an Ubuntu 24.04 container (ARM64).
- [x] Licence notices of the dependencies (`THIRD_PARTY_LICENSES.html`, cargo about) attached to every package and
      embedded in the executable (« À propos › Licences des composants », about › component licences); the CI checks
      that they follow Cargo.lock. One more licence than expected: CDLA-Permissive-2.0 (root certificates of
      webpki-roots), permissive.
- [x] Windows installer (Inno Setup, `packaging/windows/marge.iss`): no administrator rights, Start menu,
      uninstallation, a new version replaces the old one; built by the release.
- [ ] Test the Windows installer on a real machine (installation, update on top, built-in update that shows in
      "Installed apps", uninstallation).
- [ ] `winget`, Linux packages (`.deb`, Flathub), Homebrew Cask.
- [ ] Self-contained AppImage (GTK embedded with linuxdeploy) if a missing GTK 3 becomes a problem.
- [x] Windows icon (`.ico` in the executable, `build.rs`) and Linux desktop entry (`packaging/linux`).
- [x] Update check at launch (GitHub API, announced in the sidebar and in « À propos »).
- [x] Updates: persistent setting to turn it off (Settings, `settings.json`).
- [x] Updates: one-click download + installation (`src/release/selfupdate.rs`): the platform's file, SHA-256 checksum
      verified, replacement in place (`Marge.app`, AppImage or binary, `Marge.exe`), then restart. Tested on
      macOS (local disk image); Linux and Windows to be tested on real machines.
- [ ] Incomplete v0.2.0 release: the CI failed on macOS and Windows (tests), only the Linux files were published.
      To be republished (v0.2.1) so that macOS and Windows get their file and can update.
- [x] On-demand CI (27 November 2026): formatting, clippy and tests on Linux and Windows
      (`.github/workflows/ci.yml`, `gh workflow run ci.yml`; macOS: `make check` on the Mac), nothing builds on
      every push any more; binaries are only built when a tag is pushed by hand (`release.yml`).
- [ ] Only push a tag once the CI (started by hand) is green for that commit (on 27 November 2026, v0.2.0 and v0.2.1
      went out with failing tests on Windows and macOS: incomplete releases). The release workflow should check it
      itself (`gh run list --commit <sha> --workflow ci.yml`, or `workflow_run` after the CI) and refuse a tag whose
      CI failed or has not finished; say so in `docs/distribution.md` too.

### First launch and permissions

- [ ] Ask for the necessary permissions at first launch, with a welcome screen that explains why: full disk access
      on macOS (trash, Safari caches, `~/Library`), access to network and removable volumes; without blocking if
      the user refuses (partial scan flagged).
- [ ] `make reset-first-run`: simulate a first use by erasing everything Marge has put on the system — TCC
      permissions on macOS (`tccutil reset All <bundle id>`), the application's preferences and caches, first-launch
      marker — with a confirmation before erasing.

### Command line and AI agents

- [ ] Headless mode with JSON output: `marge scan FOLDER --json` (size, volume space, heaviest folders and
      extensions), `marge suggest FOLDER --json`, `marge caches --json`. A stable, versioned format, usable by
      scripts and AI agents; the foundation of `marge clean` (see Cleanup).
- [ ] MCP server (`marge mcp`, `rmcp` crate, stdio transport) on top of the JSON mode, so that coding agents measure
      the disk instead of running `du` and proposing `rm -rf`:
  - read tools: `scan` (returns a session identifier, the scan staying in memory), `summary`, `top_dirs`,
    `suggestions`, `cleanable_caches`, `disk_space`, `list_apps`;
  - a single write tool, `move_to_trash(paths)`: always filtered by `safety/`, confirmation asked of the user
    (MCP elicitation); never permanent emptying or uninstallation by an agent;
  - configurable allowed folders, and a warning in the README: paths and file names go to the model provider.

### Cleanup

- [x] Weekly automatic cleanup of development caches (`Marge --auto-clean`, launchd agent, user systemd timer,
      Windows scheduled task), enabled with a button in Cleanup, recalled in Suggestions.
- [ ] Test the real activation on the three systems (launchctl, systemctl --user, schtasks): only the file format is
      checked by the tests.
- [ ] Automatic cleanup of the trash (items older than 30 days: reliable dates on Linux through `Trash/info`,
      otherwise advise the Finder option "Remove items from the Trash after 30 days").
- [ ] Choose the frequency (every day, week, month) and the caches included, with the preferences.
- [x] Browser history, cookies and site data, restored tabs (`src/browsers/privacy.rs`): opt-in per browser and per category
      on the overview, browser closed required, whole files only (never passwords, bookmarks, extensions,
      autofill).
- [x] Temporary files unused for a week (`src/cleaning/temp.rs`), on the three systems, without touching extensions. To be
      tested on real Linux and Windows machines.
- [x] « Cookies et données de sites » (cookies and site data) spares the extensions' data; databases that mix sites
      and extensions (`Local Storage`, `Service Worker`…) stay whole.
- [ ] Keep the cookies of chosen sites (logins): requires editing the SQLite databases (`rusqlite`).
- [x] Firefox history and site icons (`src/browsers/firefox.rs`, `rusqlite`): a prior copy kept for 7 days, bookmarks
      compared before committing; Firefox is closed when clicking Clean. To be tested on a real profile.
- [ ] Safari data (protected by macOS): left to the browser for now.
- [ ] Test the erasing of browser data on real machines (Chrome, Edge, Brave, Firefox on the three systems): on
      this Mac, access to the profiles is refused without "Full Disk Access".
- [ ] Windows trash: show the size (today only the number of items).
- [ ] More caches: Gradle, Maven, Go, conda, Docker (`docker system df`), Spotify, Slack, Teams.

### Browsers

- [x] macOS: « Ranger les onglets » (put away the tabs) in Cleanup (`src/browsers/tabs/`) for Safari, Chrome, Edge, Brave,
      Arc, Vivaldi, Opera and Chromium, through AppleScript: list read, saved as a dated HTML bookmarks file in
      `~/Documents/Marge`, confirmation, then windows closed. Nothing is closed if saving fails.
- [x] Firefox (all platforms): list read from `sessionstore-backups/recovery.jsonlz4` (LZ4 decoded without a
      dependency), then Firefox quits (AppleScript `quit` on Mac).
- [x] Windows: Chromium sessions (`User Data\<profile>\Sessions\Session_*`, SNSS format replayed, open profiles read
      from `Local State`), processes found with `tasklist`, closed with `taskkill` without `/F` (`WM_CLOSE` on the
      windows).
- [x] Linux: same sessions (native packages, Flatpak and Snap), processes read from `/proc`, windows closed with
      `wmctrl -c`; without `wmctrl` (or under pure Wayland), `SIGTERM` for Chromium browsers and an explanatory
      message for Firefox.
- [ ] Test on real machines: nothing has been run outside macOS, and on this Mac session reading was only tested on
      fabricated files (macOS protects the Chrome and Firefox folders). To check: "Automation" permission, Arc and
      Opera (different AppleScript dictionaries), encrypted sessions (SNSS format version 5) and how frequent they
      are, `taskkill`'s behaviour with background processes.
- [ ] Session restored on relaunch: a browser set to "continue where you left off" reopens the closed tabs on
      Windows and Linux (and Firefox everywhere). Saying so is done; offer to turn off that setting, without
      touching the browser's files.
- [ ] Linux under Wayland: close Firefox cleanly without `wmctrl` (desktop D-Bus, GNOME extension…).
- [ ] Several Firefox profiles open at the same time: only the most recent one is read today.
- [ ] Show the number of tabs and the memory of each browser before asking (without triggering the macOS permission
      while the user has asked for nothing).

### Applications

- [ ] Test uninstallation on Windows and Linux on real machines (the code builds and passes clippy on these targets,
      but has only been run on macOS).
- [ ] Real application icons (`.icns` on Mac, the executable's icon on Windows, Linux icon theme).
- [ ] Applications installed with Homebrew Cask: go through `brew uninstall --cask --zap`.
- [ ] Last-used date (Spotlight metadata on Mac) to spot forgotten applications.
- [ ] Deeper leftovers on Mac: `Group Containers`, extensions and system services, with a dedicated confirmation.

### Videos

- [x] HEVC re-encoding tuned to play everywhere and by resolution (`src/analysis/suggest/video.rs`, `src/video/encoding.rs`, details in
      `docs/measurements.md`): 4:2:0 Main/Main 10, CRF and maximum bitrate per band (720p, 1080p, 4K), HDR10 and HLG
      kept, Dolby Vision excluded, deinterlacing, audio copied or in AAC (5.1 kept), subtitles kept (MKV for image
      subtitles). Checked with ffmpeg 9 on test videos (`cargo test real_ffmpeg -- --ignored`).
- [ ] Optional hardware encoding (VideoToolbox, NVENC, Quick Sync): 10 to 20 times faster, but bigger files at equal
      quality.
- [ ] After encoding, compare the size: if the re-encoded file is not clearly smaller, say so (and never propose to
      delete the original without a comparison).
- [ ] Test on real videos: iPhone (HEVC Dolby Vision, HLG), 4:2:2 cameras, Blu-ray (PGS, TrueHD), DVD (576i,
      anamorphic), and playback on a TV, Plex, Android and VLC.
- [x] **Batch optimisation** (series, a Plex library on a NAS): « Optimiser automatiquement… » (optimise
      automatically) in the videos card (`src/video/`, `src/ui/app/videos/`). Encoding on the computer in a
      local temporary folder, verification (duration, tracks, ≥ 10 % gain), hidden copy then replacement under the
      same name as `.mp4`, originals moved to « Originaux remplacés (Marge) » (replaced originals) with a
      `.plexignore`, emptying offered after 30 days with confirmation. Software by default, hardware as an option
      (VideoToolbox tested; NVENC and Quick Sync not tested). Progress in Suggestions and the sidebar, stop after
      the current video or right away, resumed at the next launch, computer kept awake (macOS). Video suggestion
      threshold lowered to 200 MB (720p episodes).
- [ ] Test on the real NAS: share throughput during encoding, multi-GB episodes, Plex re-indexing the `.mp4` and
      properly ignoring the originals folder (`.plexignore` on several levels).
- [ ] Choose a folder to optimise without scanning it fully (today: scan the folder, then the videos card in
      Suggestions).
- [x] During the batch: time left and end time, throughput (GB of video per hour) and its curve, space saved and
      compression ratio, on the overview and in the sidebar.
- [ ] Estimate the total duration before starting (speed measured over the first seconds).
- [ ] Keep the computer awake on Windows and Linux too (`SetThreadExecutionState`, `systemd-inhibit`).
- [ ] Pause without losing the current encode (today « Arrêter maintenant », stop now, restarts it).
- [ ] **Ship ffmpeg and ffprobe with Marge**, so nothing else has to be installed: two executables next to Marge
      (no linked libraries: Marge stays MIT / Apache-2.0, and an ffmpeg crash does not take it down), the system's
      ones as a fallback. Next to the code (`video::tool`, which would look there first):
  - Version: GPL with `libx265` (software encoding kept; licence and exact source code to provide) or LGPL without
    it (hardware encoders only, and AMD's `hevc_amf` is not handled). HEVC patents to look into.
  - Size to measure: Marge is 15 MB, a full ffmpeg much more, twice in the universal `.dmg`; a build reduced to the
    useful formats to study.
  - CI: version and SHA-256 pinned for the five targets, macOS signing and notarization, licence notices attached,
    tracking of ffmpeg vulnerabilities.
  - Another lead: an « Installer ffmpeg » button in Settings (verified download, light package).
- [x] `docs/privacy.md` now says that Marge runs `ffmpeg` itself for batch optimisation (`src/video/`).

### Files

- [x] Safeguards: cautious filter by default (≥ 1 GB, unused for a year), « Tout mettre à la corbeille » (move all
      to the trash) limited to 100 files, « J'ai vérifié la liste » (I have checked the list) box required for
      several items.
- [ ] Say what an unknown file is before deleting it: explanation of known files (`Docker.raw` = Docker's virtual
      disk, Photos library, iPhone backups, `.vmdk`…), the application that created it when it can be found, and a
      "do not delete without knowing" warning on large unidentified files.

### Scanning

- [x] Space really used (allocated blocks of sparse files) and hard links counted once (Unix).
- [ ] Space used on Windows (`GetCompressedFileSizeW`, today the apparent size).
- [ ] Show the apparent size next to the space used when they differ a lot (sparse files).
- [ ] Evicted iCloud files ("dataless"): 0 bytes locally, today counted at their apparent size.
- [ ] Free space of each disk and share in the sidebar on the home screen, measured in the background (an
      unreachable network share must not freeze the interface).
- [x] Duplicates confirmed on the full content (SHA-256), and a file changed since the scan refused when moving to
      the trash (27 November 2026).
- [ ] Scan cache to reopen the last result instantly and compare two scans (what grew).
- [x] Persistent preferences: theme, update check, scan options.
- [ ] Configurable exclusions (patterns, folders) and last folder scanned.
- [ ] Photo suggestions: RAW files already developed to JPEG/HEIC, near-identical bursts.

### Crashes and bug reports

- [x] Local crash report (`src/crash.rs`): a `panic` hook writes version, system, message, place in the code, thread,
      last task and call stack into `<logs folder>/crashes`, without sending anything.
- [x] At the next launch: « Marge s'est fermée de façon inattendue » (Marge quit unexpectedly), report shown with the
      home folder and user name masked, then « Signaler sur GitHub… » (prefilled issue, truncated if too long),
      « Copier le rapport » or « Ignorer »; offered only once.
- [x] « Signaler un bug… » (report a bug) in « À propos »: an issue with a template (what happens, what should happen,
      steps) and the system version. `Marge --crash-test` to check it all.
- [ ] Readable call stack in published versions: today symbols are stripped (`strip`), only the place in the code is
      useful. Publish the symbols separately (`.dSYM`, `.pdb`) or keep light tables.
- [ ] Also mask the file names an error message might contain (today only the home folder and the user name are).
- [ ] Crash in a background task: the interface carries on, but the task never answers (spinning indicator). Detect
      it and announce it right away rather than at the next launch.
- [ ] « Signaler un bug… » entry in the application menu.
- [ ] Log of destructive actions (moves to the trash, emptying, uninstallations, closed tabs) to explain a report and
      reassure the user about what was done.
- [x] Mention all this in `docs/privacy.md`.

### Interface

Goal: the level of a polished application used daily by demanding people (references: Finder, Linear, Raycast,
DaisyDisk). The current interface is functional but not yet at that level.

- [x] System font in several weights (SF Pro, Segoe UI Variable, Inter), Phosphor vector icons.
- [x] Integrated title bar on macOS, collapsible sidebar (⌘B, automatic on a narrow window).
- [x] Home folder scanned at launch, permanent folder picker in the top bar.
- [x] Discreet animations: navigation selection, view fades, treemap appearance, toasts.
- [x] States: scan progress, loading skeletons, empty states, access denied with the action to take.
- [x] Treemap with legend; parent folder from the keyboard (⌫, ⌘↑); shortcuts ⌘1–5, ⌘O, ⌘R, ⌘F.
- [x] Drawn application icon (window and `.app`) and « À propos » window.
- [x] New minimalist design (27 November 2026): deep blacks or off-white, warm greys, bordeaux accent; translucent
      "glass" cards on an ambient glow, without system blur (identical on the three platforms). Four sections:
      Overview (system), Analysis (chosen location, tabs Overview · Explorer · Files · Suggestions), Applications,
      Settings (with About).
- [x] Icon in the interface's colours: cream lines on bordeaux (light), rosé on warm black (dark); the Dock follows
      the system appearance (`Assets.car`), the window follows the theme.
- [x] `make run` / `make install`: the new version quits the old one and takes its place
      (`/Applications/Marge.app`, `~/.local` on Linux), a single icon in the Dock or launcher. The other copies are
      deleted (`dist/`, `target/`, trash) or forgotten by the system (old disk images, old Strata name).
- [x] Stable signature in development (`make dev-certificate`, self-signed certificate) to keep full disk access from
      one version to the next: the ad hoc signature changes with each build, it had to be granted again after each
      `make install`.
- [ ] Developer ID signing of published versions: without it, an update probably loses these permissions.
- [ ] Full design review: 4/8 px spacing grid, AA contrast checked in light and dark, table density, behaviour in a
      very small window.
- [ ] Tabular figures to align sizes (egui does not enable OpenType variants yet).
- [ ] Integrated title bar on Windows.
- [ ] Animated treemap zoom (enlarging the clicked tile) and animated going back.
- [x] **Keep the extensions' settings** when cleaning browsers (`src/browsers/privacy.rs`, « Cookies et données de sites »):
      the whole folders that were erased also held the extensions' data (Chromium: `chrome-extension_*` origins in
      `Local Storage`, `IndexedDB`, `Service Worker`; Firefox: `moz-extension+++*` in `storage/default`). Only erase
      site origins, never those of extensions (nor `Local Extension Settings`, `Sync Extension Settings`), and check
      it with a test.
- [x] Translation (27 November 2026): French (source), English, Italian and German, polite form everywhere. The
      system language if it is translated, otherwise English; manual choice in Settings (`settings.json`). The
      French text in the code is the key (`tr` / `trf`, `src/i18n.rs`), catalogues in `locales/*.json`, a test
      checks that no text is missing. Units, separators and dates according to the language.
- [ ] Next languages: Spanish, then Mandarin (a CJK font will have to be embedded, the current fonts do not have the
      ideograms).
- [ ] Have the Italian and German translations reviewed by native speakers.
- [ ] Real plurals in every language (today « élément(s) », "item(s)"…).
- [ ] Also translate the messages of the `scripts/install-linux.sh` script and of the command line (`--help`,
      `--auto-clean`), in French today.
- [ ] Global search across the whole tree (not only the file table).
- [ ] Dismiss a suggestion or an item permanently.

### Later: opening up to a community

Not a priority: only if the project attracts contributors beyond the current circle.

- [x] Documentation (README, docs/, TODO, release notes) in English, the common language of open source projects.
- [x] Interface in the system language: see the Interface section.
- [ ] A small, discreet support link (Buy Me a Coffee, Ko-fi or GitHub Sponsors): `.github/FUNDING.yml`, one line in
      the README and in the « À propos » window. Never a window that opens by itself or an insistent reminder: the
      software stays free and complete.
