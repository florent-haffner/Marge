# Safeguards

Marge deletes files: it must be impossible to make it break the system or lose application data, whatever the
button clicked.

## Provided as is

Marge is free software under the MIT and Apache-2.0 licences, provided « as is », without warranty. Its
safeguards are there so that a click never costs data: the trash rather than deletion (except for caches, old
temporary files and the trash itself, said beforehand), a confirmation for everything, a whitelist of caches that may be emptied, video
originals kept 30 days, duplicates verified byte for byte, and files modified since the scan left in place.

## What is never touched

- **System files**, on every platform: `/System`, `/Library`, `/Applications`, `/usr`, `/etc`, `/var`, `/opt`,
  `/private`, `/bin`, `/boot`, `/proc`… on macOS and Linux (except old files of the
  user's temporary folder, see below); `C:\Windows`, `Program Files`, `ProgramData`… on
  Windows (also when written `\\?\C:\…`). Nor disk roots, mount points or the home folder itself.
- **Application data**: in `~/Library` (macOS), `AppData` (Windows) or `~/.config` (Linux), only the listed
  caches can be emptied.
- **Secrets and configuration**: `.ssh`, `.gnupg`, `.aws`, `.kube`… and installed applications (`.app`).
- **Hidden items of the home folder**: anything whose name starts with a dot (`~/.bashrc`, `~/.mozilla`,
  `~/.thunderbird`, `~/.steam`, `~/.var`…) is protected, on every platform. Only the contents of the caches and
  trash folders that the Cleanup tab empties stay reachable: `~/.cache`, `~/.local/share/Trash`,
  `~/.npm/_cacache`, `~/.cargo/registry/cache` and `~/.Trash` (macOS). These folders stay visible in the scan,
  as they are often heavy. Local AI models are the only other exception, below.
- **Browsers**: cookies, passwords and histories are never touched; only caches are.

## What suggestions never offer

- no file under 1 MB (markers, locks, small caches an application expects to find);
- nothing inside a hidden folder (`~/.ollama`, `.git`…), except regenerable build caches such as `.venv`;
- no extra hard link of a file already counted: deleting it would free nothing.

## What the Files tab prevents

A home folder holds hundreds of thousands of files whose purpose is often unknown. The Files tab must not let
everything be thrown away in one move:

- **cautious default filter**: only files of at least 1 GB unused for a year are listed; « Tout afficher »
  widens the list on purpose, and a click from the overview applies only the chosen filter;
- **« Tout mettre à la corbeille » limited to 100 files**: beyond that, the button is greyed out and explains
  that the filters need narrowing;
- **list to check**: as soon as there are several items (Files tab and suggestions alike), the red button stays
  disabled until the « J'ai vérifié la liste » box is ticked.

## Smart cleanup

- The banner only measures: nothing is emptied before the user has seen the list and clicked « Nettoyer ».
- It only offers the trash, the known caches and the old temporary files of the Cleanup tab, never a file from the scan.
- Each item can be unchecked; checked browsers trigger a reminder to close them.

## Temporary files

- only the user's own temporary folder is looked at (`safety::temp_root_allowed`): `$TMPDIR` under
  `/private/var/folders` on macOS, `/tmp` and `/var/tmp` on Linux (the user's own files only),
  `%LOCALAPPDATA%\Temp` on Windows;
- each first-level item is judged as a whole: anything used in the last 7 days, owned by someone else, locked,
  unreadable, or a socket, keeps all of it; links are never followed;
- **extensions are never touched**: packages (`.crx`, `.xpi`, `.vsix`, `.appex`…), anything whose name contains
  « extension », unpacked extensions (`manifest.json` with a `manifest_version`), and what surrounds them;
- first-level folders are emptied but kept, as a running program may expect its own; Apple's (`com.apple.*`)
  are left alone;
- everything is judged again just before deleting.

## Updates

- nothing is downloaded until « Installer » is clicked; the file must match the SHA-256 published with it,
  otherwise it is deleted and nothing changes;
- only Marge itself can be replaced (`safety::update_target_allowed`): a `Marge.app` bundle, the running
  AppImage or the running executable; on Windows the running version is set aside and put back if the copy
  fails;
- the new version starts only once the old one has quit (a video batch stops cleanly and resumes).

## Browser data

- history, cookies and site data, and restored tabs are **unticked by default**; only the cache is ticked;
- ticking cookies shows that it signs you out of every site, and the confirmation lists each item with what
  is lost;
- nothing is cleared while the browser is open: the button stays greyed out, and the job checks again just
  before deleting (`privacy::erase` refuses running browsers). Firefox alone is closed by Marge, once the
  confirmation has said so: asked to quit as its menu would, never killed; if it stays open, nothing of it is
  cleared;
- only whole files and folders from a fixed list are deleted, inside a profile of a known browser
  (`safety::browser_data_allowed`); passwords (`Login Data`, `logins.json`, `key4.db`), bookmarks
  (`Bookmarks`, `places.sqlite`), autofill and search engines (`Web Data`), extensions and settings never are,
  and a unit test checks the lists;
- the data of extensions stays: where each origin has its own folder (Firefox `storage/default`, Chromium
  `IndexedDB`) theirs is skipped, and databases mixing sites and extensions (`Local Storage`, `Session Storage`,
  `Service Worker`, `WebStorage`, `webappsstore.sqlite`) are left whole, with the site data they hold;
- Firefox history shares `places.sqlite` with the bookmarks: it is the only file edited (`src/browsers/firefox.rs`,
  `safety::firefox_history_allowed`). `places.sqlite` and `favicons.sqlite` are first copied and the copies
  checked; visits and pages that are not bookmarked go in one exclusive transaction, cancelled if a bookmark
  changed or the file is damaged; then the icons of those sites. The copies hold the history, so only the user
  can read them and they are deleted after 7 days, at launch. To restore: close Firefox, remove
  `places.sqlite-wal` and `-shm` if present, and put both files back from `firefox-backups` in Marge's log
  folder;
- Safari's data is left to the browser.

## Browser tabs

- the list of tabs is **always saved before** anything is closed, in a dated HTML bookmarks file
  (`~/Documents/Marge/Onglets <date>.html`) that never overwrites an existing file;
- if saving fails, nothing is closed;
- the dialog lists the tabs and says where the file will be before « Enregistrer et fermer » is clicked;
- Marge only reads tabs when the user asks: macOS then shows its own permission request (« Automation »);
- browser session files (Windows, Linux, Firefox) are **read, never modified**;
- closing mimics the window's close button (AppleScript, `WM_CLOSE` through `taskkill` without `/F`,
  `wmctrl -c`, or `SIGTERM`, which Chromium treats as a normal exit): **never a forced kill**, the browser saves
  its state as usual. Firefox without `wmctrl` on Linux is not closed.

## Video optimisation

- a video only replaces its original after verification (same duration, every track, at least 10 % smaller);
  the final file only lands in the library once complete;
- the original is never deleted at that point: it is **moved** to « Originaux remplacés (Marge) », and put
  back if a step fails;
- only that folder can be emptied (`safety::quarantine_purge_allowed`), offered after 30 days, with a
  confirmation that says the deletion is final;
- Marge only deletes its own working files: temporaries in `marge-videos`, hidden `.marge-part` copies, the
  queue in its log folder;
- a file that already has the final name is never overwritten, and Dolby Vision is never re-encoded.

## Automatic cleanup

- it only empties the **developer caches** (Homebrew, pip/uv, npm, Cargo, Xcode DerivedData, thumbnails), which
  rebuild themselves, and on Windows the old temporary files; never the trash, browsers or documents;
- it goes through the same `cleanup::empty`, hence through `safety::cache_root_allowed`;
- the only files it writes or deletes outside the caches are its own scheduling files (launchd agent, systemd
  units), checked by `safety::own_schedule_file`; a job left under the application's former name is removed
  and replaced at launch;
- the card in the Cleanup tab says what will be emptied, with sizes, before « Activer » is clicked.

## Local AI models

- the card only measures: nothing is removed before models are ticked, listed in a confirmation that says how each
  one goes, and confirmed (with « J'ai vérifié la liste » for several);
- Ollama and Docker Model Runner models are removed **by the tool itself** (`ollama rm`, `docker model rm`), so
  that a blob shared with another model stays; Marge never deletes their files. If the tool cannot be found, the
  model cannot be ticked for removal and the card says why;
- in the Hugging Face cache and LM Studio, which live in hidden folders otherwise protected, only one model folder
  at a time may go to the trash (`safety::model_dir_allowed`): a `models--<org>--<name>` folder directly in a hub
  cache, or a `<publisher>/<repository>` folder directly in an LM Studio model folder, inside the home folder,
  never through a link; never the cache itself, its other files (`token`, `.locks`), nor anything in `.ollama`
  or `.docker`. Unit tests check each case;
- loose GGUF and safetensors files go to the trash like any user file, under the usual rules;
- detection reads only; a test checks that nothing is removed while models are listed.

## MCP server

`Marge --mcp` has no tool that deletes, moves or edits: overview, folder analysis, suggestions, cleanup preview
and models list only read (a test checks that every tool declares itself read-only). Whatever an assistant asks,
deleting happens in the window, behind the confirmations above.

## How it is guaranteed

- **A single gateway.** Moves to the trash all go through `marge::system::fs::trash_all`, which checks every path with
  the `src/safety/` rule its caller passes. Final emptying of caches (`marge::cleaning::cleanup::empty`) only accepts
  cache folders recognised by `safety::cache_root_allowed`, and temporary ones by `safety::temp_root_allowed`. A deletion requested from the tree, the table, a
  suggestion or the cleanup is refused for a protected path, with a message saying so.
- **The trash first.** Files go to the system trash, after a confirmation that lists the items. Only emptying
  caches, old temporary files and the trash is final, and the dialog says so beforehand.
- **Careful uninstallation.** It only accepts the application itself (in an Applications folder) and folders
  placed directly in a known data folder, never that folder itself nor Apple's data. If the official uninstaller
  fails (Windows, Linux), nothing else is removed.
- **Non-destructive conversions.** The `ffmpeg` scripts write a new file next to the original and `ffmpeg -n`
  never overwrites.
- **Tested.** The rules in `src/safety/` have unit tests, and an end-to-end scenario checks that cancelling
  the trash dialog leaves the file in place.

Any new destructive action must go through `src/safety/` (a repository rule, see
[Development](development.md)).
