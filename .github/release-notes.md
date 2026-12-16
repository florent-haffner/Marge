## What's new in 0.2.0

- **Local AI models**: a new card of the overview lists the models of Ollama, Docker Model Runner, the Hugging Face
  cache, LM Studio and loose GGUF or safetensors files of 500 MB or more, with their format, quantization, size,
  last use and probable duplicates. Ticked models are removed after a confirmation, by `ollama rm` or
  `docker model rm` for those tools, to the trash for the others.
- **MCP server**: `Marge --mcp` lets an AI assistant such as Claude Code read the disk overview, analyse a folder,
  list suggestions, preview the cleanup and list the local models. Read-only: deleting stays in the window. To
  register it: `claude mcp add --scope user marge -- /Applications/Marge.app/Contents/MacOS/Marge --mcp`.

## Installation

**macOS** (Apple Silicon and Intel, macOS 11 or later)

1. Download `Marge-<version>-macos-universal.dmg`, open the disk image and drag **Marge** into
   **Applications**.
2. The application is not notarized by Apple yet: on first launch, macOS says "Marge" Not Opened. Click
   **Done** (not "Move to Trash"), then remove the quarantine flag in a terminal:

   ```bash
   xattr -dr com.apple.quarantine /Applications/Marge.app
   ```

   Or open **System Settings › Privacy & Security** and click **Open Anyway** in the Security section. On
   macOS 14 and earlier, right-click Marge › **Open** also works.

**Linux** (x86_64 and ARM64): download `Marge-<version>-linux-<arch>.AppImage`, then
`chmod +x Marge-*.AppImage` and run it. GTK 3 must be installed (it is on common desktops). The `.tar.gz`
archive holds the bare binary.

**Windows** (x86_64): unzip `Marge-<version>-windows-x86_64.zip` and run `Marge.exe`. The binary is not signed
yet: SmartScreen warns on first launch (› **More info** › **Run anyway**).

For detailed video analysis, also install ffmpeg (`brew install ffmpeg`, `sudo apt install ffmpeg`,
`winget install ffmpeg`). Every file comes with its SHA-256 checksum. The interface is in French for now.
