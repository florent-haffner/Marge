# Distribution

## Publishing a version

1. Bump `version` in `Cargo.toml`, write the « What's new » section of
   [`.github/release-notes.md`](../.github/release-notes.md) (the release's text), and commit.
2. Create and push the matching tag: `git tag v0.2.0 && git push origin v0.2.0`.
3. The [`release.yml`](../.github/workflows/release.yml) workflow:
   - checks that the tag matches the version and creates the tag's GitHub release, as a draft;
   - uploads to it, with their SHA-256 checksums: the AppImage and `.tar.gz` for Linux (x86_64 and ARM64), the
     installer (`-setup.exe`) and the `.zip` for Windows.

   It can also be started by hand on an existing tag (« Run workflow »).
4. On a Mac, `make release-macos` builds the universal `.dmg` from the tag's own sources (into `dist/<tag>/`);
   `make release-macos UPLOAD=1` also uploads it, then publishes the release if Linux and Windows are there. A macOS
   runner minute counts ten times against the GitHub quota, hence the local build. Optimised builds made through
   `make` rewrite the home folder as `~` in the binary (`--remap-path-prefix`), so no local path ships with it.
5. Once the files are online, replace the old version with the new one in the links of the README's
   « Download » section, including the macOS terminal commands (file and volume names contain the version).

As soon as the release is published, installed copies of Marge announce it at their next launch (see
[Privacy](privacy.md)).

The [`ci.yml`](../.github/workflows/ci.yml) workflow runs formatting, clippy and tests on Linux and Windows
on demand only (Actions › CI › Run workflow, or `gh workflow run ci.yml`; macOS: `make check` on a Mac): nothing
builds on every push. Binaries are only built by `release.yml`, when a version tag is pushed by hand; run the CI and wait for it to pass before
tagging.

## Packages

| Platform   | Make target           | File                                            | Notes                                 |
|------------|-----------------------|-------------------------------------------------|---------------------------------------|
| macOS      | `make dmg UNIVERSAL=1`| `Marge-<version>-macos-universal.dmg`          | Apple Silicon + Intel, macOS 11+      |
| Linux      | `make appimage`       | `Marge-<version>-linux-<arch>.AppImage`        | needs `appimagetool`; GTK 3 taken from the system |
| Linux      | `make dist`           | `Marge-<version>-<triplet>.tar.gz`             | bare binary                           |
| Windows    | (workflow)            | `Marge-<version>-windows-x86_64-setup.exe`, `.zip` | Inno Setup installer (`packaging/windows/marge.iss`), per user, no admin rights; icon embedded by `build.rs` |

The application icon is drawn in code (`src/ui/icons.rs`), with a simpler drawing for small sizes, in two
styles matching the interface: cream contour lines on a bordeaux squircle (light), rosé lines on a warm
near-black one (dark). The Windows (`packaging/windows/Marge.ico`) and Linux (`packaging/linux/marge.png`)
icons are the light style: `make icons` regenerates them. `make app-macos` runs `scripts/make_app_icon.py`:
with Xcode's `actool`, an asset catalog (`Assets.car`) holds both styles so the Dock follows the system
appearance; without it, `Marge.icns` holds the light one. Inside the window, the mark and the window icon
follow the theme.

## Third-party licences

`THIRD_PARTY_LICENSES.html` holds the licence notices of every dependency, for the three systems
(`about.toml` lists the accepted licences and the targets, `about.hbs` the page). Regenerate it with
`make licenses` (needs `cargo install cargo-about@0.9.3 --features cli`, the version the CI uses) whenever `Cargo.lock` changes: the CI fails
when it is out of date, and a licence outside the accepted list stops the generation until someone decides.
It is copied into `Marge.app/Contents/Resources`, the `.zip`, the installer, the AppImage and the `.tar.gz`, and
compiled into the executable (`src/notices.rs`), so that « À propos › Licences des composants » always opens the
right notices, even after a built-in update.

## macOS signing

Without secrets, the application is signed ad hoc: Gatekeeper blocks it on first launch, and since macOS 15 the
user has to go through System Settings › Privacy & Security › Open Anyway, or run
`xattr -dr com.apple.quarantine /Applications/Marge.app` (right-click › Open is no longer enough). To sign it
with an Apple Developer account ($99/year) and notarize it, add these secrets to the repository (Settings ›
Secrets and variables › Actions):

| Secret                       | Contents                                                             |
|------------------------------|----------------------------------------------------------------------|
| `MACOS_CERTIFICATE`          | "Developer ID Application" certificate exported as `.p12`, in base64 |
| `MACOS_CERTIFICATE_PASSWORD` | password of the `.p12`                                               |
| `MACOS_SIGN_IDENTITY`        | identity name, e.g. `Developer ID Application: Name (TEAMID)`        |
| `NOTARY_KEY_P8`              | App Store Connect API key (contents of the `.p8` file)               |
| `NOTARY_KEY_ID`              | key identifier                                                       |
| `NOTARY_ISSUER`              | issuer identifier (Issuer ID)                                        |

Locally: `make dmg UNIVERSAL=1 SIGN_IDENTITY="Developer ID Application: …"` then
`make notarize UNIVERSAL=1 NOTARY_KEY=key.p8 NOTARY_KEY_ID=… NOTARY_ISSUER=…`.

## Windows signing

Not yet: SmartScreen warns on first launch. Options noted in the TODO: SignPath Foundation (free for open
source, on application) or Azure Trusted Signing.
