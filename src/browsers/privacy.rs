//! Browser traces: history, cookies and site data, saved sessions.
//!
//! Like the "Clear browsing data" dialog of each browser, but for all of them
//! at once. Every kind is opt-in, and only whole files the browser recreates
//! empty are deleted, with one exception:
//!
//! - Chromium browsers (Chrome, Edge, Brave, Arc, Vivaldi, Opera, Chromium):
//!   `History`, `Cookies`, `IndexedDB`, `Sessions`… of each profile;
//! - Firefox: cookies and site storage, saved sessions. Its history shares
//!   `places.sqlite` with the bookmarks: [`crate::browsers::firefox`] clears it inside
//!   the database, after a copy, the only file ever edited.
//!
//! Passwords, bookmarks, extensions, settings and autofill (`Web Data`, which
//! also holds the search engines) are never touched. Safari keeps its data
//! behind macOS privacy protection: its own "Clear History" does it better.
//!
//! Extensions keep data next to that of sites. Where each origin has its own
//! folder ([`origin_dirs`]), theirs stay. Databases that mix both in the same
//! files (`Local Storage`, `Session Storage`, `Service Worker`, `WebStorage`,
//! `webappsstore.sqlite`) cannot be sorted without editing: they are left.
//!
//! A browser must be closed: it holds these files open and would write them
//! back. [`erase`] refuses the browsers given as running, and every path goes
//! through [`crate::safety::browser_data_allowed`].

use crate::i18n::tr;
use std::path::{Path, PathBuf};

use crate::Error;
use crate::browsers::tabs::{Browser, session};
use crate::system::places;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    History,
    Cookies,
    Sessions,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::History, Kind::Cookies, Kind::Sessions];

    pub fn label(self) -> &'static str {
        match self {
            Kind::History => tr("Historique"),
            Kind::Cookies => tr("Cookies et données de sites"),
            Kind::Sessions => tr("Onglets restaurés"),
        }
    }

    /// What the user loses, said before they tick it.
    pub fn consequence(self) -> &'static str {
        match self {
            Kind::History => {
                tr("Pages visitées, suggestions de la barre d'adresse et sites les plus visités.")
            }
            Kind::Cookies => tr(
                "Vous déconnecte des sites et oublie leurs préférences, sauf ce qui est rangé avec les données des extensions.",
            ),
            Kind::Sessions => tr("Le navigateur ne rouvrira pas les onglets de la dernière fois."),
        }
    }
}

/// Files and folders of a profile, by browser family and kind. Paths are
/// relative to the profile folder, with `/` separators.
pub fn rel_paths(b: Browser, kind: Kind) -> &'static [&'static str] {
    match (b, kind) {
        (Browser::Safari, _) => &[],
        (Browser::Firefox, Kind::History) => &[],
        (Browser::Firefox, Kind::Cookies) => {
            &["cookies.sqlite", "cookies.sqlite-wal", "cookies.sqlite-shm"]
        }
        (Browser::Firefox, Kind::Sessions) => &["sessionstore.jsonlz4", "sessionstore-backups"],
        (_, Kind::History) => &[
            "History",
            "History-journal",
            "Visited Links",
            "Top Sites",
            "Top Sites-journal",
            "Shortcuts",
            "Shortcuts-journal",
            "Network Action Predictor",
            "Network Action Predictor-journal",
        ],
        (_, Kind::Cookies) => &[
            "Cookies",
            "Cookies-journal",
            "Network/Cookies",
            "Network/Cookies-journal",
        ],
        (_, Kind::Sessions) => &[
            "Sessions",
            "Current Session",
            "Current Tabs",
            "Last Session",
            "Last Tabs",
        ],
    }
}

/// Folders of a profile holding one entry per origin (site or extension):
/// their entries go, except those of extensions.
pub fn origin_dirs(b: Browser, kind: Kind) -> &'static [&'static str] {
    match (b, kind) {
        (Browser::Safari, _) => &[],
        (Browser::Firefox, Kind::Cookies) => &["storage/default"],
        (_, Kind::Cookies) => &["IndexedDB"],
        _ => &[],
    }
}

/// Does this entry of an [`origin_dirs`] folder belong to an extension?
/// `moz-extension+++<uuid>` in Firefox, `chrome-extension_<id>_0.…` in every
/// Chromium browser.
pub fn extension_origin(name: &str) -> bool {
    name.to_lowercase().contains("extension")
}

/// Entries to delete in `profile`: whole files, then those of each origin
/// folder that do not belong to an extension.
fn traces(b: Browser, kind: Kind, profile: &Path) -> Vec<PathBuf> {
    if edited(b, kind) {
        let places = profile.join(crate::browsers::firefox::PLACES);
        return places.is_file().then_some(places).into_iter().collect();
    }
    let mut out: Vec<PathBuf> = rel_paths(b, kind)
        .iter()
        .map(|r| profile.join(r))
        .filter(|p| p.symlink_metadata().is_ok())
        .collect();
    for dir in origin_dirs(b, kind) {
        let dir = profile.join(dir);
        // A linked folder leads outside the profile.
        if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let mut sites: Vec<PathBuf> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| !extension_origin(&e.file_name().to_string_lossy()))
            .map(|e| e.path())
            .collect();
        sites.sort();
        out.extend(sites);
    }
    out
}

/// Whether this kind is cleared inside a database rather than deleted.
pub fn edited(b: Browser, kind: Kind) -> bool {
    (b, kind) == (Browser::Firefox, Kind::History)
}

/// Is `dir` a profile of `b`? Chromium profiles hold `Preferences`, Firefox
/// profiles `prefs.js`.
fn is_profile(b: Browser, dir: &Path) -> bool {
    let marker = if b == Browser::Firefox {
        "prefs.js"
    } else {
        "Preferences"
    };
    dir.join(marker).is_file()
}

/// Profile folders of `b` under its usual roots: the root itself (Opera),
/// or its direct sub-folders (`Default`, `Profile 1`, `abcd.default-release`).
pub fn profiles(b: Browser, home: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in session::roots(b, home) {
        if is_profile(b, &root) {
            out.push(root.clone());
        }
        if let Ok(rd) = std::fs::read_dir(&root) {
            let mut dirs: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && is_profile(b, p))
                .collect();
            dirs.sort();
            out.extend(dirs);
        }
    }
    out
}

/// One kind of trace of one browser, across its profiles.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub browser: Browser,
    pub kind: Kind,
    pub paths: Vec<PathBuf>,
    pub size: u64,
}

fn size_of(p: &Path) -> u64 {
    if p.is_dir() {
        crate::system::fs::dir_size(p).map_or(0, |(s, _)| s)
    } else {
        std::fs::symlink_metadata(p).map_or(0, |m| crate::system::fs::disk_usage(&m))
    }
}

/// Traces found in `home`, per browser and kind. Kinds with nothing on disk
/// are left out. Slow-ish (measures folders): call off the UI thread.
pub fn discover_in(home: &Path) -> Vec<Item> {
    let mut out = Vec::new();
    for b in Browser::ALL {
        if !b.on_this_system() {
            continue;
        }
        let profiles = profiles(b, home);
        if profiles.is_empty() {
            continue;
        }
        for kind in Kind::ALL {
            let paths: Vec<PathBuf> = profiles
                .iter()
                .flat_map(|prof| traces(b, kind, prof))
                .collect();
            if paths.is_empty() {
                continue;
            }
            // An edited database keeps its size (and its bookmarks).
            let size = if edited(b, kind) {
                0
            } else {
                paths.iter().map(|p| size_of(p)).sum()
            };
            out.push(Item {
                browser: b,
                kind,
                paths,
                size,
            });
        }
    }
    out
}

pub fn discover() -> Vec<Item> {
    places::home().map_or_else(Vec::new, |h| discover_in(&h))
}

/// Browsers whose profile folder exists but cannot be read: on macOS, until
/// Marge has Full Disk Access.
pub fn unreadable() -> Vec<Browser> {
    let Some(home) = places::home() else {
        return Vec::new();
    };
    Browser::ALL
        .into_iter()
        .filter(|b| b.on_this_system() && *b != Browser::Safari)
        .filter(|b| {
            session::roots(*b, &home).iter().any(|r| {
                matches!(std::fs::read_dir(r), Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied)
            })
        })
        .collect()
}

/// Deletes the files of `item`, unless its browser is in `running`.
/// Returns what could not be removed.
pub fn erase(item: &Item, running: &[Browser]) -> Vec<Error> {
    if running.contains(&item.browser) {
        return vec![Error::BrowserOpen {
            browser: item.browser.label(),
        }];
    }
    let mut failed = Vec::new();
    for p in &item.paths {
        if edited(item.browser, item.kind) {
            failed.extend(crate::browsers::firefox::clear(p).err());
            continue;
        }
        if !crate::safety::browser_data_allowed(p) {
            failed.push(Error::Protected { path: p.clone() });
            continue;
        }
        let res = match p.symlink_metadata() {
            Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
            Ok(_) => std::fs::remove_file(p),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        };
        if let Err(e) = res {
            failed.push(Error::io(p, e));
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether this kind can be cleared for this browser at all.
    fn supported(b: Browser, kind: Kind) -> bool {
        edited(b, kind) || !rel_paths(b, kind).is_empty()
    }

    #[test]
    fn firefox_history_is_edited_and_safari_left_to_the_browser() {
        assert!(supported(Browser::Firefox, Kind::History));
        assert!(rel_paths(Browser::Firefox, Kind::History).is_empty());
        assert!(supported(Browser::Firefox, Kind::Cookies));
        for k in Kind::ALL {
            assert!(!supported(Browser::Safari, k));
            assert!(supported(Browser::Chrome, k));
        }
    }

    #[test]
    fn never_lists_passwords_bookmarks_or_autofill() {
        for b in Browser::ALL {
            for k in Kind::ALL {
                for r in rel_paths(b, k) {
                    for keep in [
                        "Login Data",
                        "Bookmarks",
                        "Web Data",
                        "places.sqlite",
                        "logins.json",
                        "key4.db",
                        "Preferences",
                        "Extensions",
                    ] {
                        assert_ne!(*r, keep, "{b:?} {k:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn extension_data_is_left_in_place() {
        for (b, dir, site, ext) in [
            (
                Browser::Firefox,
                "storage/default",
                "https+++example.com",
                "moz-extension+++1b2c^userContextId=4294967295",
            ),
            (
                Browser::Chrome,
                "IndexedDB",
                "https_example.com_0.indexeddb.leveldb",
                "chrome-extension_abcdef_0.indexeddb.leveldb",
            ),
        ] {
            let profile = crate::system::fs::test_dir();
            let dir = profile.path().join(dir);
            for name in [site, ext] {
                std::fs::create_dir_all(dir.join(name)).unwrap();
            }
            for mixed in [
                "Local Storage",
                "Service Worker",
                "Session Storage",
                "WebStorage",
            ] {
                std::fs::create_dir(profile.path().join(mixed)).unwrap();
            }
            std::fs::write(profile.path().join("webappsstore.sqlite"), b"x").unwrap();
            assert_eq!(
                traces(b, Kind::Cookies, profile.path()),
                [dir.join(site)],
                "{b:?}"
            );
        }
    }

    #[test]
    fn running_browser_is_refused() {
        let item = Item {
            browser: Browser::Chrome,
            kind: Kind::History,
            paths: vec![PathBuf::from("/nulle/part/History")],
            size: 0,
        };
        let errs = erase(&item, &[Browser::Chrome]);
        assert!(matches!(errs.as_slice(), [Error::BrowserOpen { .. }]));
    }
}
