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
