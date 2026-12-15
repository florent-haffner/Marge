# Measurements and suggestions

## How sizes are counted

- **Space actually used.** A sparse file (the `Docker.raw` virtual disk claims 1.8 TB for a few dozen GB
  written) counts its allocated blocks: Marge keeps the smaller of the apparent size and the allocated blocks.
  When a file system (often a network one) reports no blocks at all, the apparent size is kept.
- **Hard links counted once.** A file reachable through several paths is only counted the first time it is met.
- **Symbolic links not followed**, so nothing is counted twice and the scan never leaves the folder.
- **Current limits**:
  - on Windows, sizes are still apparent sizes;
  - APFS clones (copies sharing their blocks) are counted for each copy;
  - evicted iCloud files are counted at their apparent size although they take no local space.
- **Free space.** It is what the system reports. On macOS it does not include the "purgeable" space the Finder
  adds. The « Espace disque » card is read again every 5 seconds to reflect freed space.
- **Dates.** On volumes mounted `noatime` and on many network shares, the last-opened date is unreliable: the
  suggestions always use the more recent of the modification and access dates.

## Where suggestions come from

| Suggestion                         | Criterion                                                                          |
|------------------------------------|------------------------------------------------------------------------------------|
| Videos to re-encode (H.265/HEVC)   | ≥ 200 MB; codec and bits per pixel read by `ffprobe` when installed, estimated from the extension otherwise |
| Duplicates                         | ≥ 1 MB, same size, same samples (start, middle, end), then same SHA-256 of the whole content |
| Forgotten large files              | > 100 MB, neither modified nor opened for 2 years                                  |
| Outliers                           | > 3 standard deviations in log size within their category, unused for 6 months     |
| Caches and build artifacts         | `node_modules`, `target/`, `.venv`, `__pycache__`, DerivedData… next to a project  |
| Installers and disk images         | `.dmg`, `.pkg`, `.iso`, `.msi`… already used                                       |
| Lossless conversions               | WAV, AIFF, BMP, TIFF                                                               |
| Files to compress                  | large logs and CSV files                                                           |
| Temporary files                    | `.tmp`, `.part`, `.crdownload`, `.bak`… older than a week                          |

Every suggestion goes through the same filter (`src/analysis/suggest/mod.rs`), which applies the
[safeguards](safeguards.md): 1 MB minimum size, no hidden folder, no protected path.

## Video re-encoding

The goal: the smallest possible file at visually equal quality, playable everywhere (TVs, Plex, phones,
computers, VLC). The suggested `ffmpeg` script is built video by video from `ffprobe` (`src/analysis/suggest/video.rs`, `src/video/encoding.rs`):

| Aspect             | Setting                                                                                   |
|--------------------|-------------------------------------------------------------------------------------------|
| Codec              | HEVC (x265): ~40 % smaller than H.264 at equal quality, hardware-decoded by TVs since 2016, iPhones, Android phones and recent computers. AV1, more compact, is still poorly supported by devices older than 3 or 4 years. |
| Profile            | always 4:2:0: Main (8-bit) for an 8-bit source, Main 10 for a 10-bit or HDR source. A 4:2:2 source (camera, ProRes) would otherwise produce a "Rext" profile no TV plays. |
| Quality            | ≤ 720p: CRF 22, `slow` preset; 1080p: CRF 23, `slow`; 1440p and 4K: CRF 24, `medium` (`slow` would take hours per film). The smaller the picture, the more the TV enlarges it and shows its flaws. |
| Maximum bitrate    | 6, 12 and 30 Mb/s (VBV) for these three ranges, to stay within what phones decode and what Plex streams without transcoding. |
| HDR                | HDR10 and HLG kept (BT.2020 colours, luminance metadata checked); Dolby Vision does not survive re-encoding: such videos are not offered. |
| Interlaced         | deinterlaced (`bwdif`, one frame per field: 50i → 50p), otherwise combing shows on modern screens. |
| Audio              | AAC, AC-3, E-AC-3 and MP3 copied as is; others to AAC 192 kb/s (stereo) or AAC 5.1 384 kb/s (DTS, TrueHD, PCM, FLAC…; 7.1 downmixed to 5.1). |
| Subtitles          | kept: text → `mov_text` in the MP4; image-based (PGS, DVD) → `.mkv` file, as MP4 does not accept them. |
| Container          | MP4 with the `hvc1` tag (required by Apple devices) and `+faststart` (instant start when streaming); MKV only for image subtitles. |

Without `ffprobe` at scan time, the script keeps everything as is in a `.mkv`, Main 10 and CRF 23. The original
is never touched: the re-encoded file is written next to it (`.hevc.mp4`), without overwriting an existing file.

## Automatic batch optimisation

« Optimiser automatiquement… » in the video card (`src/video/`) handles the checked videos one by one, on
this computer, even when they sit on a NAS:

1. encoding into a local temporary folder (`marge-videos` in the system temporary folder), with the settings
   above, in software (x265) or, optionally, on the graphics chip (VideoToolbox on a Mac, NVENC or Quick Sync
   elsewhere; 10 to 20 times faster, files 20 to 40 % larger);
2. verification: HEVC codec, same duration (± 1 s or 0.5 %), as many audio and subtitle tracks, and at least
   10 % smaller; otherwise the result is discarded and the original stays in place;
3. copy next to the original under a hidden name (`.<name>.marge-part`), the original moved to
   « Originaux remplacés (Marge) » at the root of the scanned folder (same tree, with a `.plexignore` so Plex
   does not index it), then the copy takes the original's name as `.mp4`: Plex finds the same episode again. If a
   step fails, the original goes back to its place;
4. after 30 days, a Suggestions card offers to empty that folder, with confirmation: the deletion is final (a
   network share has no trash).

The computer stays awake while encoding (`caffeinate` on a Mac). The queue is saved after each video: stopped,
or interrupted by closing Marge, it is offered again at the next launch.

Duplicates are confirmed on their whole content: same size and same three 64 KiB samples only pick the
candidates, then each candidate is read in full and its SHA-256 compared. Two VM images or video projects of the
same size that differ elsewhere are never proposed. A file modified while being read is left out, and a file
modified after the scan is refused at deletion time (« modifié depuis l'analyse »).
