# Marge

**Where did your disk space go?** Marge is a fast storage analyzer for macOS, Linux and Windows, written in
Rust. It maps a folder, a disk or a mounted network share, turns it into readable statistics and suggests
concrete savings: videos to re-encode with ffmpeg, duplicates, forgotten large files, caches that rebuild
themselves… It also lists the local AI models (Ollama, Docker Model Runner, Hugging Face, LM Studio) that quietly
take tens of gigabytes, and lets an AI assistant such as Claude look at the disk through a read-only MCP server.

The interface speaks French, English, Italian and German, following the system's language (English when the
system uses another one); « Réglages » lets you pick another. This documentation quotes the French labels.

![Overview, dark theme](docs/screenshots/overview-dark.png)

| Explorer (treemap)                                    | Suggestions                                                 |
|-------------------------------------------------------|-------------------------------------------------------------|
| ![Explorer](docs/screenshots/explorer-light.png)      | ![Suggestions](docs/screenshots/suggestions-dark.png)       |
| **Files**                                             | **Overview, light theme**                                   |
| ![Files](docs/screenshots/files-dark.png)             | ![Overview](docs/screenshots/overview-light.png)            |
| **One-click cleanup**                                 | **Treemap, dark theme**                                     |
| ![Cleanup](docs/screenshots/cleanup-light.png)        | ![Explorer](docs/screenshots/explorer-dark.png)             |
| **Local AI models**                                   | **Local AI models, dark theme**                             |
| ![Local AI models](docs/screenshots/models-light.png) | ![Local AI models](docs/screenshots/models-dark.png)        |

## Features

- **Parallel scan** (rayon) of a local or network folder (SMB, NFS, AFP, SSHFS… detected automatically),
  without following symbolic links; live progress and cancellation.
- **Four sections** in the sidebar: « Vue d'ensemble » (the whole system, no folder to choose), « Analyse » (a
  chosen location in detail, with tabs at the top: Aperçu, Explorateur, Fichiers, Suggestions),
  « Applications » and « Réglages ».
- **Overview of the system**: the disk as a large ring (used, what can be freed, free), the amount that can be
  freed without risk with its one-click cleanup, advice for a healthy system (nearly full disk, big trash,
  weekly cleanup off, video originals kept aside, new version; a green check when there is nothing to do), and
  the browsers.
- **Analysis**: first asks what to analyse (home folder, Downloads, Documents, Desktop, Movies, Pictures, the
  whole disk, a network share or any other folder).
- **Aperçu** of the chosen location: size, file count, size-weighted median age, share of dormant data,
  breakdown by type (ring chart), data age, size distribution, heaviest extensions and folders. Everything is
  recomputed as you go down the tree.
- **Explorer**: an expandable tree showing each item's share, and a two-level squarified treemap (click to zoom
  in, right-click to reveal in the Finder / Explorer).
- **Files**: a virtualized table, sortable (size, name, dates) and filterable (name, category, minimum size,
  inactivity). To stay on the safe side, it first lists only files of at least 1 GB unused for a year
  (« Tout afficher » shows the rest), and « Tout mettre à la corbeille » stops at 100 files at a time.
- **Suggestions**:
  - videos to re-encode in H.265/HEVC (codec and bits per pixel read by `ffprobe` when it is installed,
    estimated from the extension otherwise) → an `ffmpeg` script that writes a `.hevc.mp4` next to the
    original, tuned per resolution so it plays everywhere (TVs, Plex, phones, VLC): 4:2:0 Main or Main 10,
    HDR kept, audio and subtitles kept (see [docs/measurements.md](docs/measurements.md));
    « Optimiser automatiquement… » does it itself for a whole series, even on a NAS: each verified video takes
    its original's place under the same name (Plex finds it again), and the original is kept for 30 days in a
    folder Plex ignores; while it runs, the overview shows the time left (and the expected end), the
    throughput in GB of video per hour with its trend, the space saved and the compression achieved;
  - duplicates, identical byte for byte (same size, same samples, then same SHA-256 of the whole content);
  - forgotten large files (> 100 MB, neither modified nor opened for 2 years);
  - outliers (> 3 standard deviations in log size within their category, unused for 6 months);
  - regenerable caches and build artifacts (`node_modules`, `target/`, `.venv`, `__pycache__`, DerivedData…);
  - installers and disk images already used; WAV/AIFF/BMP/TIFF to convert losslessly; large logs and CSV files
    to compress; temporary files and interrupted downloads.
- **Cleanup**: size of the trash, of browser caches (Chrome, Safari, Firefox, Edge, Brave, Arc) and of developer
  tool caches (Homebrew, pip/uv, npm, Cargo, Xcode), emptied in one click after confirmation (« Voir le
  détail » on the overview).
- **Browsers**: per browser, tick what to clear: cache (ticked by default), history, cookies and site data,
  restored tabs (unticked, opt-in). Whole files the browser recreates empty are deleted, only while the browser
  is closed (Firefox is closed for you, after confirmation); passwords, bookmarks, extensions, settings and
  autofill are never touched. Firefox history shares its file with the bookmarks: it is cleared inside it, with
  the icons of the sites, after a copy kept 7 days. Safari's data is protected by macOS and left to it.
- **Local AI models**: a card of the overview lists the models of Ollama (read through its manifests, a blob
  shared by several models counted once), Docker Model Runner, the Hugging Face cache (per repository), LM Studio,
  and GGUF or safetensors files of 500 MB or more elsewhere in the home folder: tool, name, format, quantization,
  size, last use, and probable duplicates (the same model in several tools or quantizations). Ticked models are
  removed after a confirmation that lists them: by `ollama rm` or `docker model rm` for those tools, to the trash
  for the others.
- **MCP server**: `Marge --mcp` lets an AI assistant read the disk overview, analyse a folder, list suggestions,
  preview the cleanup and list the local models. Read-only: deleting stays in the window (see
  [Using Marge from Claude Code](#using-marge-from-claude-code)).
- **Smart cleanup**: right at launch, the overview announces
  what can be freed safely (trash, browser and developer caches, old temporary files). One click opens the list of what will be
  emptied, all checked; nothing goes without that approval, and you can ask for it to be repeated every week.
- **Browser tabs**: « Ranger les onglets » saves the list of open tabs from Safari, Chrome, Firefox, Edge, Brave,
  Arc, Vivaldi, Opera or Chromium to a bookmarks file you can import again (`~/Documents/Marge`), then closes
  their windows after confirmation. On a Mac the list comes from the browser (AppleScript); on Windows and Linux,
  and for Firefox everywhere, from the session file the browser keeps up to date. Windows are closed the way
  their close button does (`WM_CLOSE`, `wmctrl`), never by force.
- **Automatic cleanup**: after showing exactly what will be emptied, one button asks the system (launchd,
  systemd, Task Scheduler) to empty the developer caches, which rebuild themselves, every week. Never the trash,
  browsers or documents; it can be turned off from the same place.
- **Applications**: installed applications (Mac, Windows, Linux) with their size, and clean uninstallation
  together with their data:
  - **macOS**: the application goes to the trash, then its data in `~/Library` (Application Support, Caches,
    Preferences, Containers, Saved Application State, HTTPStorages, WebKit, LaunchAgents), found by its exact
    identifier or its names; Apple's own applications are never offered;
  - **Windows**: the official uninstaller registered by the application runs, then its folders in `%APPDATA%`
    and `%LOCALAPPDATA%` go to the trash;
  - **Linux**: `flatpak uninstall`, `snap remove` or the package manager (`apt`, `dnf`, `pacman`, `zypper`)
    through `pkexec`, AppImage to the trash, then `~/.config`, `~/.local/share`, `~/.cache`, `~/.var/app` or
    `~/snap`;
  - each data folder is listed and can be unchecked; if the uninstaller fails, nothing else is removed.
- **Interface**: minimal design in deep blacks or warm off-white, warm greys and a bordeaux accent; translucent
  « glass » cards over a soft ambient glow, drawn the same way on macOS, Linux and Windows (no system blur).
  System font, vector icons, collapsible sidebar, integrated title bar on macOS. Nothing is scanned at launch;
  the picker at the top of Analysis switches locations at any time.
- **Settings**, kept between launches (`settings.json` in Marge's configuration folder): theme (system, light,
  dark), update check at launch, analysis options (hidden files are skipped by default, except regenerable caches
  such as `.venv`, `.gradle` or `.next`), weekly cleanup, and About (version, links, shortcuts).
- **Updates**: at launch, Marge asks GitHub whether a newer version exists and, if so, says so discreetly at
  the bottom of the sidebar and in « Réglages ». « Installer » there downloads the file published for this
  system (`.dmg` on macOS, the AppImage or `.tar.gz` on Linux, whichever is running, `.zip` on Windows),
  refuses it unless its SHA-256 matches the published one, and puts it in place of the running copy, where it
  is: still one Marge, same place in the Dock or launcher; « Redémarrer » then opens the new version. A release is
  only announced once its file for this system is built. A build made from source (`make run`) says « dev » and
  its commit (`Marge --version`) and is never offered an update: it follows the repository. A single
  anonymous request to check, with nothing about the machine or the disk; offline, nothing shows. Turn the check
  off with `--no-update-check` or the environment variable `MARGE_NO_UPDATE_CHECK=1`, or for good in
  « Réglages ».
- **Crashes**: a report stays on the machine; at the next launch Marge shows it (home folder and user name
  masked) and offers to report it through a prefilled GitHub issue, never sent without you. « Signaler un bug… »
  in « Réglages ».
- **Shortcuts**: ⌘1 to ⌘4 for the sections, ⌘O pick a folder, ⌘R rescan, ⌘F filter files, ⌘B sidebar, ⌫ or ⌘↑
  parent folder, Esc deselect (Ctrl instead of ⌘ on Linux and Windows).

## Safeguards

Marge never does anything silly to the system:

- **no system file** and **no application data** is ever touched, on any platform: only listed caches and
  old temporary files can be emptied, never extensions, and secrets (`.ssh`, `.gnupg`, `.aws`…) as well as the hidden items of the home folder are excluded,
  except one model folder at a time of the Hugging Face cache or LM Studio;
- the rules in `src/safety/` apply to **every** action, whatever the button clicked;
- deletion goes **through the system trash**, after a confirmation that lists the items; only emptying caches
  and the trash is final, and it says so beforehand;
- conversions delete nothing, and cookies, passwords and histories are never touched.

Details are in [docs/safeguards.md](docs/safeguards.md). Marge sends nothing over the network apart from one
anonymous request to check for updates: see [docs/privacy.md](docs/privacy.md).

## Download

The links below always download the [latest version](https://github.com/florent-haffner/Marge/releases/latest)
([all versions](https://github.com/florent-haffner/Marge/releases)).

| System                                  | File                                                                                       |
| --------------------------------------- | ------------------------------------------------------------------------------------------ |
| macOS 11+ (Apple Silicon and Intel)     | [Marge-macos-universal.dmg](https://github.com/florent-haffner/Marge/releases/latest/download/Marge-macos-universal.dmg) |
| Windows (x86_64)                        | [Installer](https://github.com/florent-haffner/Marge/releases/latest/download/Marge-windows-x86_64-setup.exe) · [portable .zip](https://github.com/florent-haffner/Marge/releases/latest/download/Marge-windows-x86_64.zip) |
| Linux x86_64                            | [AppImage](https://github.com/florent-haffner/Marge/releases/latest/download/Marge-linux-x86_64.AppImage) · [.tar.gz](https://github.com/florent-haffner/Marge/releases/latest/download/Marge-x86_64-unknown-linux-gnu.tar.gz) |
| Linux ARM64                             | [AppImage](https://github.com/florent-haffner/Marge/releases/latest/download/Marge-linux-aarch64.AppImage) · [.tar.gz](https://github.com/florent-haffner/Marge/releases/latest/download/Marge-aarch64-unknown-linux-gnu.tar.gz) |

Each file is also on the release page under its numbered name (`Marge-<version>-…`), with its SHA-256 checksum
(`.sha256`).

### macOS

Open the `.dmg` and drag Marge into Applications. The application is not notarized by Apple yet, so on first
launch macOS shows « Élément « Marge » non ouvert » ("Marge" Not Opened). Click **Done** (not « Move to
Trash »), then remove the quarantine flag that macOS puts on downloaded files:

```bash
xattr -dr com.apple.quarantine /Applications/Marge.app
```

Or, without a terminal: **System Settings › Privacy & Security**, Security section, **Open Anyway**, then
confirm (the button stays for about an hour after the blocked launch). On macOS 14 and earlier, right-click
Marge › **Open** also works.

Everything from the terminal (download, install, first launch):

```bash
curl -LO https://github.com/florent-haffner/Marge/releases/latest/download/Marge-macos-universal.dmg
hdiutil attach -nobrowse -mountpoint /tmp/Marge Marge-macos-universal.dmg
ditto /tmp/Marge/Marge.app /Applications/Marge.app
hdiutil detach /tmp/Marge
xattr -dr com.apple.quarantine /Applications/Marge.app
open /Applications/Marge.app
```

### Linux

Copy this line into a terminal: it installs the latest version for your user (no root), with its entry in
the applications menu. Run it again to update; afterwards Marge also updates itself from « Réglages ».

```bash
curl -fsSL https://raw.githubusercontent.com/florent-haffner/Marge/master/scripts/install-linux.sh | sh
```

It picks the newest release already built for your processor (x86_64 or ARM64; just after a new tag, the
previous one until the new one is ready), checks its SHA-256, puts the binary in
`~/.local/bin/Marge` and adds `marge.desktop` and its icon to `~/.local/share`
([read the script](scripts/install-linux.sh)). GTK 3 must be installed (it is on GNOME, KDE, Xfce… desktops).

Or by hand: make the AppImage executable (`chmod +x Marge-*.AppImage`) and run it; the `.tar.gz` archive holds
the bare binary.

### Windows

Run the installer (`…-setup.exe`): it installs Marge for your user, without administrator rights, in
`%LOCALAPPDATA%\Programs\Marge`, adds it to the Start menu (and, if you tick it, to the desktop), and lists it in
« Installed apps » to uninstall it. A newer installer replaces the installed version; Marge also updates itself
from « Réglages ». The installer and Marge are not signed yet: SmartScreen warns on first launch
(› **More info** › **Run anyway**).

Portable: unzip the `.zip` and run `Marge.exe`.

## Building from source

You need the Rust toolchain (edition 2024, Rust ≥ 1.88):

```bash
brew install rustup && rustup default stable   # macOS; elsewhere: https://rustup.rs
```

Optional, for detailed video analysis: `ffmpeg` (which provides `ffprobe`).

```bash
brew install ffmpeg        # macOS
sudo apt install ffmpeg    # Debian / Ubuntu
winget install ffmpeg      # Windows
```

On Linux, building also needs the GTK headers for the folder dialog (`sudo apt install libgtk-3-dev`).

## Usage

```bash
make run                     # build, put it in place of the installed Marge, start it here
make run DIR=/Volumes/NAS    # same, scanning a folder straight away
make install                 # optimized build in place of the installed Marge, then open it
make release                 # optimized binary in target/release/Marge
make app-macos               # dist/Marge.app bundle
make dmg UNIVERSAL=1         # universal macOS disk image (Apple Silicon + Intel)
make dist                    # archive of the binary for the current platform
make appimage                # Linux: AppImage (needs appimagetool)
make icons                   # regenerate the Windows and Linux icons from the drawn icon
```

`make run` and `make install` keep a single application: the running Marge is asked to quit, then the new
build replaces the content of `/Applications/Marge.app` (macOS) or `~/.local/bin/Marge` with its
`marge.desktop` (Linux), so the Dock or launcher keeps one icon, where it was. Every other copy then goes:
on macOS the build's bundle, copies in `dist/`, `target/` or the trash are deleted, and the system forgets the
ones that no longer exist (old disk images, the former Strata); a copy you put elsewhere is only reported. On macOS each build is
signed ad hoc, so permissions such as Full Disk Access have to be granted again after an update; run
`make dev-certificate` once to sign `make install` and `make run` builds with a local certificate and keep them.

The Makefile finds `cargo` even when rustup (installed by Homebrew) is not on the shell's PATH.

On the command line:

```text
Marge [FOLDER] [--view overview|summary|explorer|files|suggestions|apps|settings] [--app NAME] [--theme system|light|dark] [--lang fr|en|it|de] [--no-update-check]
```

`--screenshot FILE.png` saves the window once the scan is done, then quits (used for the screenshots in this
README; see [docs](docs/README.md) to regenerate them).

## Using Marge from Claude Code

`Marge --mcp` starts an [MCP](https://modelcontextprotocol.io) server on standard input and output instead of the
window. Register it once, with the path of the installed executable:

```bash
claude mcp add --scope user marge -- /Applications/Marge.app/Contents/MacOS/Marge --mcp
```

On Linux the path is `~/.local/bin/Marge` (or the AppImage), on Windows
`%LOCALAPPDATA%\Programs\Marge\Marge.exe`. Other MCP clients (Claude Desktop…) take the same command.

| Tool              | What it returns                                                                       |
|-------------------|---------------------------------------------------------------------------------------|
| `disk_overview`   | capacity of the disk (total, used, free), what can be freed without risk, AI models   |
| `analyze_folder`  | a folder's size, counts, breakdown by type, largest folders and files                 |
| `suggestions`     | Marge's suggestions for a folder, with what each item would save                      |
| `cleanup_preview` | what the cleanup would empty (trash, caches, old temporary files), with sizes         |
| `local_models`    | the local AI models, how each tool removes them, probable duplicates                  |

Every tool only reads: nothing is deleted, moved or changed from the assistant. To free space, it tells you what
to remove, and you do it in Marge's window, behind its usual confirmation. Folder analyses follow the
« Réglages » options (hidden files, other disks).

## Documentation

The [`docs/`](docs/README.md) folder covers:

- [how sizes are measured and where suggestions come from](docs/measurements.md);
- [the safeguards](docs/safeguards.md) and [privacy](docs/privacy.md);
- [the code architecture](docs/architecture.md), [development](docs/development.md) (`make check`, tests, Git
  rules) and [distribution](docs/distribution.md) (publishing a version, macOS signing).

What comes next is in [TODO.md](TODO.md) (in French).

## License

Marge is distributed under either of the following licenses, at your option:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE));
- MIT license ([LICENSE-MIT](LICENSE-MIT)).

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Marge shall be
dual licensed as above, without any additional terms or conditions.

The licences of the projects Marge is built with are in [THIRD_PARTY_LICENSES.html](THIRD_PARTY_LICENSES.html),
shipped with every package and shown from « À propos » (all MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, Boost, the
CDLA-Permissive-2.0 of the root certificates, and the OFL and Ubuntu Font licences of the bundled fonts).
