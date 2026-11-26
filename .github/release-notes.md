## Installation

**macOS** (Apple Silicon et Intel, macOS 11 ou plus récent)

1. Télécharge `Strata-<version>-macos-universal.dmg`, ouvre l'image disque et glisse **Strata** dans
   **Applications**.
2. Si l'application n'est pas encore signée par un compte développeur Apple, macOS la bloque au premier
   lancement : clic droit sur Strata › **Ouvrir**, puis confirme ; ou, dans un terminal :
   `xattr -dr com.apple.quarantine /Applications/Strata.app`.

**Linux** (x86_64 et ARM64) : télécharge `Strata-<version>-linux-<arch>.AppImage`, puis
`chmod +x Strata-*.AppImage` et lance-le. GTK 3 doit être installé (c'est le cas sur les bureaux courants).
L'archive `.tar.gz` contient le binaire seul.

**Windows** (x86_64) : décompresse `Strata-<version>-windows-x86_64.zip` et lance `Strata.exe`. Le binaire n'est
pas encore signé : SmartScreen avertit au premier lancement (› **Informations complémentaires** › **Exécuter
quand même**).

Pour une analyse fine des vidéos, installe aussi ffmpeg (`brew install ffmpeg`, `sudo apt install ffmpeg`,
`winget install ffmpeg`). Chaque fichier est accompagné de son empreinte SHA-256.
