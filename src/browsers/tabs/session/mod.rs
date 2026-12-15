//! Open tabs read from the session files browsers keep on disk, where no
//! scripting interface exists (Windows, Linux, and Firefox everywhere).
//!
//! Read-only: these files belong to the browser and are never modified.
//!
//! - Chromium browsers append their session to `<profile>/Sessions/Session_*`
//!   in the SNSS format: a list of commands (tab created in a window, page
//!   loaded, tab closed…) replayed here to rebuild the open tabs. The profiles
//!   open at the moment are named in `Local State`.
//! - Firefox writes `<profile>/sessionstore-backups/recovery.jsonlz4` every
//!   few seconds: JSON compressed with LZ4 behind a `mozLz40` header.
//!
//! Both lag a few seconds behind the browser: a tab opened just before may
//! be missing from the list.

mod chromium;
mod firefox;

use chromium::chromium_sessions;
pub use chromium::snss_tabs;
use firefox::firefox;
pub use firefox::{firefox_tabs, mozlz4};

use super::{Browser, Tab};
use crate::i18n::{tr, trf};
use crate::{Error, Result};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Folders holding a browser's profiles on this platform, most common first.
pub fn roots(b: Browser, home: &Path) -> Vec<PathBuf> {
    let env = |var: &str| std::env::var_os(var).map(PathBuf::from);
    let mut out = Vec::new();
    if cfg!(target_os = "windows") {
        let (local, roaming) = (env("LOCALAPPDATA"), env("APPDATA"));
        let at = |base: &Option<PathBuf>, rel: &str| base.as_ref().map(|d| d.join(rel));
        out.extend(match b {
            Browser::Chrome => at(&local, r"Google\Chrome\User Data"),
            Browser::Edge => at(&local, r"Microsoft\Edge\User Data"),
            Browser::Brave => at(&local, r"BraveSoftware\Brave-Browser\User Data"),
            Browser::Vivaldi => at(&local, r"Vivaldi\User Data"),
            Browser::Opera => at(&roaming, r"Opera Software\Opera Stable"),
            Browser::Chromium => at(&local, r"Chromium\User Data"),
            Browser::Firefox => at(&roaming, r"Mozilla\Firefox\Profiles"),
            Browser::Safari | Browser::Arc => None,
        });
    } else if cfg!(target_os = "macos") {
        let support = home.join("Library/Application Support");
        out.extend(
            match b {
                Browser::Chrome => Some("Google/Chrome"),
                Browser::Edge => Some("Microsoft Edge"),
                Browser::Brave => Some("BraveSoftware/Brave-Browser"),
                Browser::Vivaldi => Some("Vivaldi"),
                Browser::Opera => Some("com.operasoftware.Opera"),
                Browser::Chromium => Some("Chromium"),
                Browser::Arc => Some("Arc/User Data"),
                Browser::Firefox => Some("Firefox/Profiles"),
                Browser::Safari => None,
            }
            .map(|rel| support.join(rel)),
        );
    } else {
        // Native package, then Flatpak and Snap.
        let rels: &[&str] = match b {
            Browser::Chrome => &[
                ".config/google-chrome",
                ".var/app/com.google.Chrome/config/google-chrome",
            ],
            Browser::Edge => &[
                ".config/microsoft-edge",
                ".var/app/com.microsoft.Edge/config/microsoft-edge",
            ],
            Browser::Brave => &[
                ".config/BraveSoftware/Brave-Browser",
                ".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser",
            ],
            Browser::Vivaldi => &[
                ".config/vivaldi",
                ".var/app/com.vivaldi.Vivaldi/config/vivaldi",
            ],
            Browser::Opera => &[".config/opera", ".var/app/com.opera.Opera/config/opera"],
            Browser::Chromium => &[
                ".config/chromium",
                ".var/app/org.chromium.Chromium/config/chromium",
                "snap/chromium/common/chromium",
            ],
            Browser::Firefox => &[
                ".mozilla/firefox",
                ".var/app/org.mozilla.firefox/.mozilla/firefox",
                "snap/firefox/common/.mozilla/firefox",
            ],
            Browser::Safari | Browser::Arc => &[],
        };
        out.extend(rels.iter().map(|rel| home.join(rel)));
    }
    out
}

/// Open tabs of `b`, read from its session files.
pub fn read(b: Browser, home: &Path) -> Result<Vec<Tab>> {
    let roots: Vec<PathBuf> = roots(b, home).into_iter().filter(|r| r.is_dir()).collect();
    if roots.is_empty() {
        return Err(Error::Browser(
            tr("dossier du profil introuvable : liste des onglets impossible à lire").into(),
        ));
    }
    if let Some(root) = roots.iter().find(|r| denied(std::fs::read_dir(r).err())) {
        return Err(Error::Browser(if cfg!(target_os = "macos") {
            trf(
                "macOS refuse l'accès au dossier de {} : Réglages Système › Confidentialité et \
                 sécurité › Accès complet au disque, puis cochez Marge",
                &[&b.label()],
            )
        } else {
            trf("accès refusé à {}", &[&root.display()])
        }));
    }
    if b == Browser::Firefox {
        return firefox(&roots);
    }
    let files: Vec<Vec<u8>> = roots
        .iter()
        .flat_map(|r| chromium_sessions(r))
        .filter_map(|f| std::fs::read(f).ok())
        .collect();
    let mut tabs = Vec::new();
    let mut unreadable = false;
    for data in &files {
        match snss_tabs(data) {
            Some(t) => tabs.extend(t),
            None => unreadable = true,
        }
    }
    if tabs.is_empty() && unreadable {
        // Version 5 of the format is encrypted with the system's keychain.
        return Err(Error::Browser(
            tr("session chiffrée par le navigateur : liste des onglets illisible").into(),
        ));
    }
    Ok(tabs)
}

fn denied(e: Option<std::io::Error>) -> bool {
    e.is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The most recently written file among `paths`.
fn newest(paths: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    paths
        .into_iter()
        .filter_map(|p| Some((modified(&p)?, p)))
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads this machine's real sessions and prints only how many tabs were
    /// found (no address): `cargo test real_sessions -- --ignored --nocapture`.
    #[test]
    #[ignore = "reads this machine's browser sessions"]
    fn real_sessions() {
        let home = crate::system::places::home().expect("home");
        for b in [
            Browser::Chrome,
            Browser::Firefox,
            Browser::Edge,
            Browser::Brave,
        ] {
            match read(b, &home) {
                Ok(tabs) => println!("{}: {} onglet(s)", b.label(), tabs.len()),
                Err(e) => println!("{}: {e}", b.label()),
            }
        }
    }
}
