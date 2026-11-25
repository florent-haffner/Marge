## Installation sur macOS

1. Télécharge `Strata-<version>-macos-universal.dmg` (Apple Silicon et Intel, macOS 11 ou plus récent).
2. Ouvre l'image disque et glisse **Strata** dans **Applications**.
3. Premier lancement : l'application n'est pas encore signée par un compte développeur Apple, donc macOS la
   bloque. Fais un clic droit sur Strata › **Ouvrir**, puis confirme ; ou, dans un terminal :
   `xattr -dr com.apple.quarantine /Applications/Strata.app`.

Pour une analyse fine des vidéos, installe aussi ffmpeg (`brew install ffmpeg`).
Linux et Windows arriveront dans une prochaine version.
