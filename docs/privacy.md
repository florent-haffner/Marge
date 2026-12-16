# Privacy

Marge analyses the disk **locally**. It has no account, no telemetry, no usage statistics and no crash report
sent automatically.

## The only network request: updates

At launch, Marge sends an anonymous request to GitHub's public API
(`api.github.com/repos/florent-haffner/Marge/releases/latest`) to find out whether a newer version exists.

- **What goes out**: the machine's IP address (unavoidable for any connection) and a `User-Agent` header
  `Marge/<version>`. Nothing about the machine, the disk, the files or the user.
- **What comes back**: the latest version number. The page opened on click is built by Marge from that number,
  not from an address supplied by the server.
- **Offline**: nothing shows and nothing blocks; the check runs again at the next launch.
- **Installing**: only when « Installer » is clicked, Marge downloads the release file for this system and its
  `.sha256` from `github.com/florent-haffner/Marge/releases/download/v<version>/`, an address it builds from
  the version number. The file goes to the temporary folder and is deleted at the next launch.
- **To turn it off**: start Marge with `--no-update-check`, or set the environment variable
  `MARGE_NO_UPDATE_CHECK=1`. It never runs during tests nor with `--screenshot`.

## Firefox history

Before clearing it, Marge copies Firefox's history, bookmarks and site icons to `firefox-backups` in its log
folder, readable by the user only, and deletes the copy after 7 days, at launch. Nothing is sent anywhere.

## Automatic cleanup

When turned on, it only writes a scheduling file (`~/Library/LaunchAgents/…` on macOS,
`~/.config/systemd/user/…` on Linux, a « Marge » task on Windows) and the outcome of each run (date, space
freed) in `~/Library/Logs/Marge`, `~/.local/state/marge` or `%LOCALAPPDATA%\Marge`. Nothing is sent
anywhere.

## Preferences

The settings (theme, update check, analysis options) are written to `settings.json` in Marge's configuration
folder (`~/Library/Application Support/Marge`, `%APPDATA%\Marge`, `~/.config/marge`), on this machine
only.

## Browser tabs

The list of tabs (addresses and titles) is only read when you click « Ranger les onglets », and never leaves the
machine: it is only saved in `~/Documents/Marge`. On Windows and Linux, and for Firefox everywhere, it comes
from the session file the browser keeps on disk, read without being modified.

## Crashes

If Marge crashes, it writes a report on the machine, in `~/Library/Logs/Marge/crashes` (macOS),
`%LOCALAPPDATA%\Marge\crashes` (Windows) or `~/.local/state/marge/crashes` (Linux): version, system, error
message, place in the code, last task started. Nothing is sent. At the next launch, Marge shows the report,
with the home folder and user name masked, and offers to report it: the button opens a prefilled GitHub issue
that you read and send yourself, or copies the report. Dismissed or reported, it is not offered again (the file
stays, renamed `… .vu.txt`). « Signaler un bug… » in « À propos » opens an empty issue that only holds the
version and the system.

## Local AI models

To list the models, Marge reads files on this machine only: Ollama's manifests, Docker's `models.json`, the
Hugging Face and LM Studio folders, and the names and sizes of large GGUF and safetensors files in the home
folder. It starts no tool and sends nothing. Removing a model runs `ollama rm` or `docker model rm` locally, which
only talk to the tool on this machine.

## MCP server

`Marge --mcp` answers the AI assistant that started it, on this machine, and opens no network port. What it
answers (paths and names of folders and files, sizes, model names) is read by that assistant: with a cloud
assistant such as Claude, it is sent to the assistant's provider like the rest of the conversation. Ask only
about folders you are willing to share. The server reads and never deletes.

## External tools

`ffprobe`, when installed, reads video metadata locally. The suggested `ffmpeg` scripts are never run by Marge:
you read them and run them yourself. The one exception is batch optimisation (« Optimiser automatiquement… » in the
videos card, `src/video/`), which you start yourself: Marge then runs `ffmpeg` on your computer, in a local
temporary folder; nothing is sent anywhere.
